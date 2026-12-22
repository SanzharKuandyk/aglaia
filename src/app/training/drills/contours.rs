//! Cross-Contour Wrapping: curved organic tubes, torso beans and twisting
//! ribbons with flip-free parallel-transport surface contour rings.

use std::f64::consts::TAU;

use xilem::{
    kurbo::{Point, Rect},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{
        Camera, Vec3, closed_poly, dashed_stroke, open_poly, parallel_transport_frames,
        round_stroke,
    },
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ContourShape {
    #[default]
    Tube,
    Bean,
    Ribbon,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ContourType {
    #[default]
    Rings,
    SpineAndRings,
    Mesh,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub shape: ContourShape,
    pub contour: ContourType,
    pub dynamic_twist: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub camera: Camera,
    pub shape: ContourShape,
    pub spine: Vec<Vec3>,
    pub radii: Vec<f64>,
    pub twist_total: f64,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0xC0A7_0007);
    let camera = Camera::new(5.2, 0.56);

    let p0 = Vec3::new(
        rng.range(-0.95, -0.55),
        rng.range(-0.95, -0.45),
        rng.range(-0.4, 0.4),
    );
    let p3 = Vec3::new(
        rng.range(0.55, 0.95),
        rng.range(0.45, 0.95),
        rng.range(-0.4, 0.4),
    );
    let bend_x = rng.range(-0.9, 0.9);
    let bend_y = rng.range(-0.6, 0.6);
    let bend_z = if settings.dynamic_twist {
        rng.range(-0.95, 0.95)
    } else {
        rng.range(-0.45, 0.45)
    };
    let p1 = p0.lerp(p3, 0.33) + Vec3::new(bend_x, bend_y, bend_z);
    let p2 = p0.lerp(p3, 0.67) + Vec3::new(-bend_x * 0.6, -bend_y * 0.5, -bend_z * 0.7);

    let samples = 25usize;
    let mut spine = Vec::with_capacity(samples);
    let mut radii = Vec::with_capacity(samples);
    let base_r = match settings.shape {
        ContourShape::Bean => rng.range(0.42, 0.52),
        ContourShape::Tube => rng.range(0.28, 0.38),
        ContourShape::Ribbon => rng.range(0.32, 0.42),
    };
    for i in 0..samples {
        let t = i as f64 / (samples - 1) as f64;
        let u = 1.0 - t;
        let pt =
            p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t);
        spine.push(pt);
        let r = match settings.shape {
            ContourShape::Bean => {
                // Soft rounded ends + subtle torso waist pinch in the middle.
                let cap = (t * std::f64::consts::PI).sin().powf(0.45).max(0.18);
                let pinch = 1.0 - 0.16 * (-(t - 0.5).powi(2) / 0.04).exp();
                base_r * cap * pinch
            }
            ContourShape::Tube => {
                // Slight taper from root to tip (like a hair lock or limb).
                base_r * (1.0 - 0.35 * t)
            }
            ContourShape::Ribbon => base_r * (1.0 - 0.20 * t),
        };
        radii.push(r);
    }

    // Center spine around origin for clean framing.
    let mean = spine.iter().copied().fold(Vec3::ZERO, |a, b| a + b) * (1.0 / samples as f64);
    for pt in &mut spine {
        *pt = *pt - mean;
    }

    let twist_total = if settings.dynamic_twist {
        rng.range(1.4, 3.2) * rng.sign()
    } else {
        rng.range(0.4, 1.2) * rng.sign()
    };

    Instance {
        camera,
        shape: settings.shape,
        spine,
        radii,
        twist_total,
    }
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    alpha: f32,
) {
    draw_form(p, ctx, inst, settings.contour, true, alpha, false);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    // Only outer silhouette so the artist draws the wrapping cross-contours.
    draw_form(p, ctx, inst, ContourType::Rings, false, 0.72, false);
}

pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    opts: CompareOptions,
) {
    draw_form(p, ctx, inst, settings.contour, true, opts.opacity, true);
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(
        0xC001_5588,
        Settings {
            shape: ContourShape::Tube,
            contour: ContourType::Rings,
            dynamic_twist: false,
        },
    );
    draw_form(p, ctx, &inst, ContourType::Rings, true, 0.94, false);
}

fn draw_form<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    contour: ContourType,
    show_interior: bool,
    alpha: f32,
    accent_interior: bool,
) {
    let scale = 0.80;
    let lw = ctx.stroke_width * 1.3;
    let ink = ctx.ink().with_alpha(alpha);
    let accent = ctx.guide_accent(alpha);
    let frames = parallel_transport_frames(&inst.spine);
    let n = inst.spine.len();

    let mut left_env = Vec::with_capacity(n);
    let mut right_env = Vec::with_capacity(n);

    if inst.shape == ContourShape::Ribbon {
        for i in 0..n {
            let t = i as f64 / (n - 1).max(1) as f64;
            let (_tan, norm, binorm) = frames[i];
            let a = t * inst.twist_total;
            let w_dir = norm * a.cos() + binorm * a.sin();
            let r = inst.radii[i];
            if let (Some(l), Some(ri)) = (
                inst.camera
                    .project(inst.spine[i] - w_dir * r, ctx.rect, scale),
                inst.camera
                    .project(inst.spine[i] + w_dir * r, ctx.rect, scale),
            ) {
                left_env.push(l);
                right_env.push(ri);
            }
        }
        if left_env.len() >= 2 && right_env.len() >= 2 {
            p.stroke(open_poly(&left_env), &round_stroke(lw * 1.15), ink)
                .draw();
            p.stroke(open_poly(&right_env), &round_stroke(lw * 1.15), ink)
                .draw();
            p.stroke(
                xilem::kurbo::Line::new(left_env[0], right_env[0]),
                &round_stroke(lw),
                ink,
            )
            .draw();
            p.stroke(
                xilem::kurbo::Line::new(*left_env.last().unwrap(), *right_env.last().unwrap()),
                &round_stroke(lw),
                ink,
            )
            .draw();
            if show_interior {
                let col = if accent_interior {
                    accent
                } else {
                    accent.with_alpha(alpha * 0.85)
                };
                for i in (2..left_env.len().saturating_sub(1)).step_by(3) {
                    p.stroke(
                        xilem::kurbo::Line::new(left_env[i], right_env[i]),
                        &round_stroke(lw * 0.9),
                        col,
                    )
                    .draw();
                }
            }
        }
        return;
    }

    // Build projected silhouette envelope from screen-space normals along the spine.
    let proj_spine: Vec<Point> = inst
        .spine
        .iter()
        .filter_map(|&v| inst.camera.project(v, ctx.rect, scale))
        .collect();
    if proj_spine.len() != n {
        return;
    }
    for i in 0..n {
        let dir2 = if i == 0 {
            proj_spine[1] - proj_spine[0]
        } else if i + 1 == n {
            proj_spine[n - 1] - proj_spine[n - 2]
        } else {
            proj_spine[i + 1] - proj_spine[i - 1]
        };
        let len = dir2.hypot().max(1e-3);
        let perp2 = xilem::kurbo::Vec2::new(-dir2.y / len, dir2.x / len);
        // Project one radial unit to convert 3D radius into screen pixels at this depth.
        let (_, norm, _) = frames[i];
        let screen_r = inst
            .camera
            .project(inst.spine[i] + norm * inst.radii[i], ctx.rect, scale)
            .map_or(10.0, |q| q.distance(proj_spine[i]));
        let alt_r = inst
            .camera
            .project(inst.spine[i] + frames[i].2 * inst.radii[i], ctx.rect, scale)
            .map_or(screen_r, |q| q.distance(proj_spine[i]));
        let r_px = screen_r.max(alt_r);
        left_env.push(proj_spine[i] - perp2 * r_px);
        right_env.push(proj_spine[i] + perp2 * r_px);
    }

    // Outer closed contour silhouette.
    let mut silhouette = left_env.clone();
    silhouette.extend(right_env.iter().rev().copied());
    if !accent_interior && show_interior {
        p.fill(closed_poly(&silhouette), ctx.shade_fill(0.56, alpha * 0.65))
            .draw();
    }
    p.stroke(closed_poly(&silhouette), &round_stroke(lw * 1.2), ink)
        .draw();

    // Subtle start-cap hint in Solve mode so orientation toward/away from camera is readable.
    draw_ring(
        p,
        inst.camera,
        inst.spine[0],
        frames[0].1,
        frames[0].2,
        inst.radii[0],
        ctx.rect,
        scale,
        lw * 0.95,
        if show_interior {
            accent
        } else {
            ink.with_alpha(alpha * 0.55)
        },
        ink.with_alpha(alpha * 0.25),
    );

    if !show_interior {
        return;
    }

    let ring_col = if accent_interior {
        accent
    } else {
        accent.with_alpha(alpha * 0.88)
    };
    let back_col = ring_col.with_alpha(alpha * 0.28);

    // Latitude cross-contour rings along the spine.
    for i in (3..n.saturating_sub(2)).step_by(3) {
        let (_, norm, binorm) = frames[i];
        draw_ring(
            p,
            inst.camera,
            inst.spine[i],
            norm,
            binorm,
            inst.radii[i],
            ctx.rect,
            scale,
            lw,
            ring_col,
            back_col,
        );
    }
    draw_ring(
        p,
        inst.camera,
        inst.spine[n - 1],
        frames[n - 1].1,
        frames[n - 1].2,
        inst.radii[n - 1],
        ctx.rect,
        scale,
        lw * 0.95,
        ring_col,
        back_col,
    );

    if matches!(contour, ContourType::SpineAndRings | ContourType::Mesh) {
        p.stroke(
            open_poly(&proj_spine),
            &dashed_stroke(lw * 0.85, lw * 3.0, lw * 2.4),
            ring_col.with_alpha(alpha * 0.65),
        )
        .draw();
    }

    if contour == ContourType::Mesh {
        // 4 lengthwise contour ribs twisting along the surface.
        for rib in 0..4 {
            let base_a = (rib as f64 / 4.0) * TAU;
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let t = i as f64 / (n - 1).max(1) as f64;
                let a = base_a + t * inst.twist_total * 0.45;
                let (_, norm, binorm) = frames[i];
                let off = norm * a.cos() + binorm * a.sin();
                if off.z >= -0.08
                    && let Some(pt) =
                        inst.camera
                            .project(inst.spine[i] + off * inst.radii[i], ctx.rect, scale)
                {
                    pts.push(pt);
                }
            }
            if pts.len() >= 2 {
                p.stroke(
                    open_poly(&pts),
                    &round_stroke(lw * 0.75),
                    ring_col.with_alpha(alpha * 0.55),
                )
                .draw();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ring<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    cam: Camera,
    center: Vec3,
    u: Vec3,
    v: Vec3,
    radius: f64,
    rect: Rect,
    scale: f64,
    lw: f64,
    front_col: xilem::Color,
    back_col: xilem::Color,
) {
    let steps = 36usize;
    let mut front_seg = Vec::new();
    let mut back_seg = Vec::new();
    for i in 0..=steps {
        let a = (i as f64 / steps as f64) * TAU;
        let normal = u * a.cos() + v * a.sin();
        let Some(pt) = cam.project(center + normal * radius, rect, scale) else {
            continue;
        };
        if normal.z >= -0.02 {
            if back_seg.len() >= 2 {
                p.stroke(
                    open_poly(&back_seg),
                    &dashed_stroke(lw * 0.75, lw * 2.2, lw * 2.2),
                    back_col,
                )
                .draw();
            }
            back_seg.clear();
            front_seg.push(pt);
        } else {
            if front_seg.len() >= 2 {
                p.stroke(open_poly(&front_seg), &round_stroke(lw), front_col)
                    .draw();
            }
            front_seg.clear();
            back_seg.push(pt);
        }
    }
    if front_seg.len() >= 2 {
        p.stroke(open_poly(&front_seg), &round_stroke(lw), front_col)
            .draw();
    }
    if back_seg.len() >= 2 {
        p.stroke(
            open_poly(&back_seg),
            &dashed_stroke(lw * 0.75, lw * 2.2, lw * 2.2),
            back_col,
        )
        .draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contours_all_shapes_generate_valid_spines() {
        for shape in [ContourShape::Tube, ContourShape::Bean, ContourShape::Ribbon] {
            for seed in 0..80 {
                let inst = generate(
                    seed,
                    Settings {
                        shape,
                        contour: ContourType::Mesh,
                        dynamic_twist: true,
                    },
                );
                assert_eq!(inst.spine.len(), inst.radii.len());
                assert!(inst.radii.iter().all(|&r| r > 0.0 && r.is_finite()));
            }
        }
    }
}
