//! Boxes in Space: single cubes, contrapposto torso pairs and planar head blocks
//! with perspective convergence, X-ray back edges and horizon/VP rays.

use xilem::{
    kurbo::{Circle, Line, Point, Rect},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{
        BOX_EDGE_FACES, BOX_EDGES, BOX_FACES, BoxGeom, Camera, Mat3, Vec3, clip_line_to_rect,
        closed_poly, dashed_stroke, round_stroke,
    },
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BoxPreset {
    #[default]
    SingleCube,
    TorsoPair,
    HeadBlock,
    Bust,
    BoxLimb,
    RotatedStack,
    Cluster,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Perspective {
    Mild,
    #[default]
    Standard,
    Dramatic,
}

impl Perspective {
    fn camera(self, pitch: f64) -> Camera {
        match self {
            Self::Mild => Camera::new(6.8, 0.36).with_pitch(pitch),
            Self::Standard => Camera::new(4.8, 0.62).with_pitch(pitch),
            Self::Dramatic => Camera::new(3.5, 0.96).with_pitch(pitch),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum VpGuide {
    Off,
    #[default]
    Horizon,
    FullRays,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub preset: BoxPreset,
    pub perspective: Perspective,
    pub vp_guide: VpGuide,
    pub xray: bool,
    pub level_horizon: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preset: BoxPreset::SingleCube,
            perspective: Perspective::Standard,
            vp_guide: VpGuide::Horizon,
            xray: false,
            level_horizon: true,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub camera: Camera,
    pub boxes: Vec<BoxGeom>,
    pub preset: BoxPreset,
    /// Index of the closest corner on the primary box (starter Y-junction for `Solve` mode).
    pub starter_corner: usize,
    pub light: Vec3,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0xB0C5_0001);
    let light = Vec3::new(-0.45, 0.72, 0.52).normalized();

    for _ in 0..32 {
        let yaw = rng.range(-1.35, 1.35);
        let pitch = rng.range(-0.62, 0.62);
        let roll = if settings.level_horizon {
            0.0
        } else {
            rng.range(-0.42, 0.42)
        };
        let cam_pitch = if settings.level_horizon {
            rng.range(-0.34, 0.34)
        } else {
            rng.range(-0.28, 0.28)
        };
        let camera = settings.perspective.camera(cam_pitch);
        let boxes = match settings.preset {
            BoxPreset::SingleCube => {
                let rot = Mat3::from_euler(yaw, pitch, roll);
                let half = Vec3::new(
                    rng.range(0.72, 0.96),
                    rng.range(0.72, 0.96),
                    rng.range(0.72, 0.96),
                );
                vec![BoxGeom::new(half, rot, Vec3::ZERO)]
            }
            BoxPreset::TorsoPair => {
                // Ribcage (upper) and pelvis (lower) with contrapposto twist/tilt.
                let base_yaw = rng.range(-1.05, 1.05);
                let base_pitch = rng.range(-0.32, 0.32);
                let rib_tilt = rng.range(-0.26, 0.26);
                let pelvis_tilt = -rib_tilt * rng.range(0.55, 1.15);
                let twist = rng.range(-0.42, 0.42);
                let bend = rng.range(-0.26, 0.30);
                let rib_rot = Mat3::from_euler(base_yaw + twist * 0.5, base_pitch + bend, rib_tilt);
                let pel_rot = Mat3::from_euler(base_yaw - twist * 0.5, base_pitch, pelvis_tilt);
                let rib = BoxGeom::new(
                    Vec3::new(0.66, 0.54, 0.44),
                    rib_rot,
                    Vec3::new(0.0, 0.60, 0.0),
                );
                let pelvis = BoxGeom::new(
                    Vec3::new(0.58, 0.36, 0.40),
                    pel_rot,
                    Vec3::new(0.0, -0.58, 0.0),
                );
                vec![pelvis, rib]
            }
            BoxPreset::HeadBlock => {
                let rot = Mat3::from_euler(
                    rng.range(-1.15, 1.15),
                    rng.range(-0.55, 0.52),
                    if settings.level_horizon {
                        0.0
                    } else {
                        rng.range(-0.32, 0.32)
                    },
                );
                let cranium =
                    BoxGeom::new(Vec3::new(0.68, 0.72, 0.72), rot, Vec3::new(0.0, 0.16, 0.0));
                let jaw_offset = rot.mul_vec(Vec3::new(0.0, -0.68, 0.18));
                let jaw = BoxGeom::new(
                    Vec3::new(0.46, 0.28, 0.46),
                    rot,
                    Vec3::new(0.0, 0.16, 0.0) + jaw_offset,
                );
                vec![cranium, jaw]
            }
            BoxPreset::Bust => {
                // Linked pelvis -> ribcage -> neck -> head block with natural twist & tilt.
                let base_yaw = rng.range(-0.95, 0.95);
                let base_pitch = rng.range(-0.24, 0.24);
                let pel_tilt = rng.range(-0.20, 0.20);
                let rib_tilt = -pel_tilt * rng.range(0.6, 1.1);
                let twist = rng.range(-0.34, 0.34);
                let head_yaw = base_yaw + twist + rng.range(-0.45, 0.45);
                let head_pitch = base_pitch + rng.range(-0.32, 0.28);
                let pel_rot = Mat3::from_euler(base_yaw - twist * 0.4, base_pitch, pel_tilt);
                let rib_rot = Mat3::from_euler(base_yaw + twist * 0.5, base_pitch + 0.08, rib_tilt);
                let neck_rot =
                    Mat3::from_euler(base_yaw + twist * 0.75, base_pitch + 0.04, rib_tilt * 0.4);
                let head_rot = Mat3::from_euler(head_yaw, head_pitch, rib_tilt * 0.25);

                let pelvis = BoxGeom::new(
                    Vec3::new(0.50, 0.28, 0.34),
                    pel_rot,
                    Vec3::new(0.0, -0.82, 0.0),
                );
                let rib = BoxGeom::new(
                    Vec3::new(0.58, 0.44, 0.38),
                    rib_rot,
                    Vec3::new(0.0, -0.02, 0.0),
                );
                let neck_pos = rib.center + rib_rot.mul_vec(Vec3::new(0.0, 0.56, -0.04));
                let neck = BoxGeom::new(Vec3::new(0.18, 0.16, 0.18), neck_rot, neck_pos);
                let head_pos = neck_pos + neck_rot.mul_vec(Vec3::new(0.0, 0.46, 0.08));
                let head = BoxGeom::new(Vec3::new(0.36, 0.42, 0.40), head_rot, head_pos);
                vec![pelvis, rib, neck, head]
            }
            BoxPreset::BoxLimb => {
                // Two hinged elongated boxes (upper limb + forearm/shin) bent in 3D.
                let yaw = rng.range(-1.1, 1.1);
                let pitch = rng.range(-0.52, 0.52);
                let upper_rot = Mat3::from_euler(yaw, pitch, rng.range(-0.35, 0.35));
                let bend = rng.range(0.45, 1.55) * rng.sign();
                let lower_rot = upper_rot.mul_mat(Mat3::from_euler(
                    rng.range(-0.28, 0.28),
                    bend,
                    rng.range(-0.18, 0.18),
                ));
                let upper_half = Vec3::new(0.28, 0.62, 0.26);
                let lower_half = Vec3::new(0.22, 0.58, 0.22);
                let upper_center = upper_rot.mul_vec(Vec3::new(0.0, 0.42, 0.0));
                let elbow = upper_center + upper_rot.mul_vec(Vec3::new(0.0, -upper_half.y, 0.0));
                let lower_center =
                    elbow + lower_rot.mul_vec(Vec3::new(0.0, -(lower_half.y + 0.08), 0.0));
                vec![
                    BoxGeom::new(upper_half, upper_rot, upper_center),
                    BoxGeom::new(lower_half, lower_rot, lower_center),
                ]
            }
            BoxPreset::RotatedStack => {
                // Three boxes stacked along a shared axis with distinct yaws in one camera.
                let base_yaw = rng.range(-0.9, 0.9);
                let tilt = if settings.level_horizon {
                    0.0
                } else {
                    rng.range(-0.24, 0.24)
                };
                let bot = BoxGeom::new(
                    Vec3::new(0.76, 0.28, 0.66),
                    Mat3::from_euler(base_yaw, rng.range(-0.10, 0.10), tilt),
                    Vec3::new(0.0, -0.66, 0.0),
                );
                let mid = BoxGeom::new(
                    Vec3::new(0.56, 0.30, 0.52),
                    Mat3::from_euler(
                        base_yaw + rng.range(0.38, 0.95),
                        rng.range(-0.08, 0.08),
                        tilt,
                    ),
                    Vec3::new(rng.range(-0.08, 0.08), -0.04, rng.range(-0.08, 0.08)),
                );
                let top = BoxGeom::new(
                    Vec3::new(0.42, 0.32, 0.42),
                    Mat3::from_euler(
                        base_yaw - rng.range(0.42, 1.05),
                        rng.range(-0.08, 0.08),
                        tilt,
                    ),
                    Vec3::new(rng.range(-0.10, 0.10), 0.60, rng.range(-0.10, 0.10)),
                );
                vec![bot, mid, top]
            }
            BoxPreset::Cluster => {
                // Three overlapping/intersecting boxes at contrasting angles for depth reading.
                let main_rot = Mat3::from_euler(yaw, pitch * 0.65, roll);
                let main = BoxGeom::new(Vec3::new(0.72, 0.52, 0.54), main_rot, Vec3::ZERO);
                let side_x = rng.sign();
                let cross = BoxGeom::new(
                    Vec3::new(0.38, 0.66, 0.40),
                    Mat3::from_euler(yaw + side_x * rng.range(0.45, 0.95), pitch * 0.4, roll),
                    Vec3::new(
                        side_x * 0.52,
                        rng.range(-0.22, 0.24),
                        rng.range(-0.22, 0.28),
                    ),
                );
                let accent = BoxGeom::new(
                    Vec3::new(0.48, 0.28, 0.36),
                    Mat3::from_euler(
                        yaw - side_x * rng.range(0.55, 1.05),
                        rng.range(-0.28, 0.28),
                        roll,
                    ),
                    Vec3::new(-side_x * 0.42, rng.range(0.18, 0.42), rng.range(0.16, 0.44)),
                );
                vec![main, cross, accent]
            }
        };

        let unit_rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        if boxes.iter().all(|b| is_readable(b, camera, unit_rect)) {
            let starter_corner = closest_corner(&boxes[0], camera);
            return Instance {
                camera,
                boxes,
                preset: settings.preset,
                starter_corner,
                light,
            };
        }
    }

    // Fallback guaranteed-readable classic 3/4 cube.
    let camera = settings.perspective.camera(0.18);
    let primary = BoxGeom::new(
        Vec3::new(0.82, 0.82, 0.82),
        Mat3::from_euler(0.58, 0.26, 0.0),
        Vec3::ZERO,
    );
    let starter_corner = closest_corner(&primary, camera);
    Instance {
        camera,
        boxes: vec![primary],
        preset: settings.preset,
        starter_corner,
        light,
    }
}

fn is_readable(b: &BoxGeom, cam: Camera, rect: Rect) -> bool {
    let eye = cam.eye_world();
    let mut visible_faces = 0;
    for f in 0..6 {
        let n = b.face_normal(f);
        let to_eye = (eye - b.face_center(f)).normalized();
        let facing = n.dot(to_eye);
        if facing > 0.12 {
            visible_faces += 1;
        }
    }
    if visible_faces < 2 {
        return false;
    }
    let mut projected = [Point::ZERO; 8];
    for (i, c) in b.corners.iter().enumerate() {
        let Some(pt) = cam.project(*c, rect, 1.0) else {
            return false;
        };
        projected[i] = pt;
    }
    for &(a, b_idx) in &BOX_EDGES {
        if projected[a].distance(projected[b_idx]) < 5.0 {
            return false;
        }
    }
    true
}

fn closest_corner(b: &BoxGeom, cam: Camera) -> usize {
    let mut best = 0;
    let mut best_z = f64::NEG_INFINITY;
    for (i, &c) in b.corners.iter().enumerate() {
        let cz = cam.to_camera(c).z;
        if cz > best_z {
            best_z = cz;
            best = i;
        }
    }
    best
}

pub(crate) fn paint_canvas_guides<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
) {
    if settings.vp_guide == VpGuide::Off {
        return;
    }
    let scale = unit_scale(inst.preset);
    // Keep on-canvas perspective guides subtle on paper so strokes stay dominant.
    draw_vp_guides(p, ctx, inst, settings.vp_guide, scale, 0.34);
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    alpha: f32,
) {
    let scale = unit_scale(inst.preset);
    if settings.vp_guide != VpGuide::Off {
        draw_vp_guides(p, ctx, inst, settings.vp_guide, scale, alpha * 0.7);
    }
    draw_boxes(p, ctx, inst, scale, settings.xray, true, alpha, false);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    let scale = unit_scale(inst.preset);
    let primary = &inst.boxes[0];
    let c0 = inst.starter_corner;
    let Some(p0) = inst.camera.project(primary.corners[c0], ctx.rect, scale) else {
        return;
    };
    let ink = ctx.ink().with_alpha(0.72);
    let lw = ctx.stroke_width * 1.4;
    // Draw the three edges radiating from the closest corner (the Y-junction).
    for &(a, b) in &BOX_EDGES {
        let other = if a == c0 {
            Some(b)
        } else if b == c0 {
            Some(a)
        } else {
            None
        };
        if let Some(other_idx) = other
            && let Some(p1) = inst
                .camera
                .project(primary.corners[other_idx], ctx.rect, scale)
        {
            p.stroke(Line::new(p0, p1), &round_stroke(lw), ink).draw();
            p.fill(Circle::new(p1, lw * 1.35), ink).draw();
        }
    }
    p.fill(
        Circle::new(p0, lw * 1.7),
        ctx.colors.accent.with_alpha(0.85),
    )
    .draw();
}

pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    opts: CompareOptions,
) {
    let scale = unit_scale(inst.preset);
    let alpha = opts.opacity;
    if opts.show_construction {
        let vp_mode = if settings.vp_guide == VpGuide::Off {
            VpGuide::Horizon
        } else {
            settings.vp_guide
        };
        draw_vp_guides(p, ctx, inst, vp_mode, scale, alpha * 0.85);
    }
    draw_boxes(p, ctx, inst, scale, true, false, alpha, true);
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(0x12AB_44C9, Settings::default());
    draw_vp_guides(p, ctx, &inst, VpGuide::Horizon, 0.86, 0.55);
    draw_boxes(p, ctx, &inst, 0.86, true, true, 0.95, false);
}

fn unit_scale(preset: BoxPreset) -> f64 {
    match preset {
        BoxPreset::SingleCube => 0.82,
        BoxPreset::TorsoPair => 0.72,
        BoxPreset::HeadBlock => 0.78,
        BoxPreset::Bust => 0.64,
        BoxPreset::BoxLimb => 0.66,
        BoxPreset::RotatedStack => 0.68,
        BoxPreset::Cluster => 0.70,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_boxes<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    scale: f64,
    xray: bool,
    shaded: bool,
    alpha: f32,
    accent_wire: bool,
) {
    let eye = inst.camera.eye_world();
    let mut order: Vec<usize> = (0..inst.boxes.len()).collect();
    order.sort_by(|&a, &b| {
        let za = inst.camera.to_camera(inst.boxes[a].center).z;
        let zb = inst.camera.to_camera(inst.boxes[b].center).z;
        za.total_cmp(&zb)
    });

    let wire_color = if accent_wire {
        ctx.guide_accent(alpha)
    } else {
        ctx.ink().with_alpha(alpha)
    };
    let hidden_color = wire_color.with_alpha(alpha * 0.38);
    let lw = ctx.stroke_width * 1.35;

    for idx in order {
        let b = &inst.boxes[idx];
        let mut pts = [Point::ZERO; 8];
        for (i, &c) in b.corners.iter().enumerate() {
            let Some(pt) = inst.camera.project(c, ctx.rect, scale) else {
                return;
            };
            pts[i] = pt;
        }
        let mut face_vis = [false; 6];
        for (f, vis) in face_vis.iter_mut().enumerate() {
            *vis = b.face_visible(f, eye);
        }

        if shaded {
            for (f, &vis) in face_vis.iter().enumerate() {
                if !vis {
                    continue;
                }
                let n = b.face_normal(f);
                let ndl = (n.dot(inst.light) * 0.5 + 0.5).clamp(0.0, 1.0);
                let fill = ctx.shade_fill(ndl, alpha);
                let quad = [
                    pts[BOX_FACES[f][0]],
                    pts[BOX_FACES[f][1]],
                    pts[BOX_FACES[f][2]],
                    pts[BOX_FACES[f][3]],
                ];
                p.fill(closed_poly(&quad), fill).draw();
            }
        }

        if xray {
            for (e_idx, &(a, b_idx)) in BOX_EDGES.iter().enumerate() {
                let (f0, f1) = BOX_EDGE_FACES[e_idx];
                if !face_vis[f0] && !face_vis[f1] {
                    p.stroke(
                        Line::new(pts[a], pts[b_idx]),
                        &dashed_stroke(lw * 0.85, lw * 2.8, lw * 2.4),
                        hidden_color,
                    )
                    .draw();
                }
            }
        }

        for (e_idx, &(a, b_idx)) in BOX_EDGES.iter().enumerate() {
            let (f0, f1) = BOX_EDGE_FACES[e_idx];
            if face_vis[f0] || face_vis[f1] {
                let is_silhouette = face_vis[f0] != face_vis[f1];
                let width = if is_silhouette { lw * 1.25 } else { lw * 0.9 };
                p.stroke(
                    Line::new(pts[a], pts[b_idx]),
                    &round_stroke(width),
                    wire_color,
                )
                .draw();
            }
        }

        // For HeadBlock, draw subtle front centerline + brow cross on the cranium box.
        if inst.preset == BoxPreset::HeadBlock && idx == 0 && face_vis[1] {
            let top_mid = (b.corners[6] + b.corners[7]) * 0.5;
            let bot_mid = (b.corners[4] + b.corners[5]) * 0.5;
            let left_mid = (b.corners[4] + b.corners[7]) * 0.5;
            let right_mid = (b.corners[5] + b.corners[6]) * 0.5;
            let guide = ctx.guide_accent(alpha * 0.78);
            if let (Some(a), Some(b_pt)) = (
                inst.camera.project(top_mid, ctx.rect, scale),
                inst.camera.project(bot_mid, ctx.rect, scale),
            ) {
                p.stroke(Line::new(a, b_pt), &round_stroke(lw * 0.85), guide)
                    .draw();
            }
            if let (Some(a), Some(b_pt)) = (
                inst.camera.project(left_mid, ctx.rect, scale),
                inst.camera.project(right_mid, ctx.rect, scale),
            ) {
                p.stroke(Line::new(a, b_pt), &round_stroke(lw * 0.85), guide)
                    .draw();
            }
        }
    }
}

fn draw_vp_guides<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    mode: VpGuide,
    scale: f64,
    alpha: f32,
) {
    let lw = ctx.stroke_width * 0.85;
    let horizon_color = ctx.guide_accent(alpha * 0.65);
    if let Some((h0, h1)) = inst.camera.horizon_line(ctx.rect, scale) {
        p.stroke(
            Line::new(h0, h1),
            &dashed_stroke(lw, lw * 4.5, lw * 3.5),
            horizon_color,
        )
        .draw();
    }
    if mode != VpGuide::FullRays {
        return;
    }
    let primary = &inst.boxes[0];
    let axes = [primary.rot.cx, primary.rot.cy, primary.rot.cz];
    let ray_color = ctx.guide_accent(alpha * 0.45);
    for (axis_idx, axis) in axes.iter().enumerate() {
        let Some(vp) = inst.camera.vanishing_point(*axis, ctx.rect, scale) else {
            continue;
        };
        // Pick two representative edges along this axis and extend toward VP.
        let pairs: &[(usize, usize)] = match axis_idx {
            0 => &[(0, 1), (3, 2), (4, 5), (7, 6)],
            1 => &[(0, 3), (1, 2), (4, 7), (5, 6)],
            _ => &[(0, 4), (1, 5), (2, 6), (3, 7)],
        };
        for &(a, b) in pairs.iter().take(2) {
            if let (Some(pa), Some(pb)) = (
                inst.camera.project(primary.corners[a], ctx.rect, scale),
                inst.camera.project(primary.corners[b], ctx.rect, scale),
            ) {
                let far = if pa.distance(vp) > pb.distance(vp) {
                    pa
                } else {
                    pb
                };
                if let Some((c0, c1)) = clip_line_to_rect(far, vp, ctx.rect) {
                    p.stroke(
                        Line::new(c0, c1),
                        &dashed_stroke(lw * 0.8, lw * 3.0, lw * 3.0),
                        ray_color,
                    )
                    .draw();
                }
            }
        }
        if ctx.rect.contains(vp) {
            p.fill(
                Circle::new(vp, lw * 3.0),
                ctx.colors.accent.with_alpha(alpha),
            )
            .draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_500_seeds_are_deterministic_and_finite() {
        let rect = Rect::new(0.0, 0.0, 800.0, 600.0);
        for preset in [
            BoxPreset::SingleCube,
            BoxPreset::TorsoPair,
            BoxPreset::HeadBlock,
            BoxPreset::Bust,
            BoxPreset::BoxLimb,
            BoxPreset::RotatedStack,
            BoxPreset::Cluster,
        ] {
            for persp in [
                Perspective::Mild,
                Perspective::Standard,
                Perspective::Dramatic,
            ] {
                let settings = Settings {
                    preset,
                    perspective: persp,
                    ..Settings::default()
                };
                for seed in 0..60 {
                    let a = generate(seed, settings);
                    let b = generate(seed, settings);
                    assert_eq!(a.boxes.len(), b.boxes.len());
                    assert_eq!(a.boxes[0].corners, b.boxes[0].corners);
                    for bx in &a.boxes {
                        for c in bx.corners {
                            let pt = a.camera.project(c, rect, unit_scale(preset)).unwrap();
                            assert!(pt.x.is_finite() && pt.y.is_finite());
                        }
                    }
                }
            }
        }
    }
}
