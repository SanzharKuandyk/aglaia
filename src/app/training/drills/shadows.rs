//! Light & Shadow Solver: unshaded wireframe primitive(s) + 3D directional light
//! arrow with ground drop-line -> reveal form terminator and convex-hull cast shadow.

use std::f64::consts::TAU;

use xilem::{
    kurbo::{Circle, Line, Point},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{
        BOX_EDGES, BOX_FACES, BoxGeom, Camera, Mat3, Vec3, closed_poly, convex_hull_2d,
        dashed_stroke, draw_light_arrow, open_poly, project_to_ground, round_stroke,
    },
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

const GROUND_Y: f64 = -0.82;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ShadowSubject {
    #[default]
    Box,
    Sphere,
    Cylinder,
    Cluster,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LightRig {
    #[default]
    FrontThreeQuarter,
    Dramatic,
    Free,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ShadowStyle {
    #[default]
    TwoValue,
    ThreeValue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub subject: ShadowSubject,
    pub rig: LightRig,
    pub style: ShadowStyle,
}

#[derive(Clone, Debug)]
pub(crate) enum Primitive {
    Box(Box<BoxGeom>),
    Sphere {
        center: Vec3,
        radius: f64,
    },
    Cylinder {
        base: Vec3,
        height: f64,
        radius: f64,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub camera: Camera,
    pub light: Vec3,
    pub primitives: Vec<Primitive>,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0x5AD0_0004);
    let camera = Camera::new(5.4, 0.56).with_pitch(0.28);

    // Light direction points FROM origin TOWARD the light source.
    let (az, elev) = match settings.rig {
        LightRig::FrontThreeQuarter => (rng.range(0.35, 1.15) * rng.sign(), rng.range(0.45, 0.98)),
        LightRig::Dramatic => (rng.range(1.15, 2.35) * rng.sign(), rng.range(0.32, 0.85)),
        LightRig::Free => (rng.range(-2.6, 2.6), rng.range(0.32, 1.15)),
    };
    let light = Vec3::new(az.sin() * elev.cos(), elev.sin(), az.cos() * elev.cos()).normalized();

    let primitives = match settings.subject {
        ShadowSubject::Box => {
            let half = Vec3::new(
                rng.range(0.55, 0.78),
                rng.range(0.55, 0.78),
                rng.range(0.55, 0.78),
            );
            let yaw = rng.range(-1.1, 1.1);
            vec![Primitive::Box(Box::new(BoxGeom::new(
                half,
                Mat3::rot_y(yaw),
                Vec3::new(0.0, GROUND_Y + half.y, 0.0),
            )))]
        }
        ShadowSubject::Sphere => {
            let r = rng.range(0.72, 0.88);
            vec![Primitive::Sphere {
                center: Vec3::new(0.0, GROUND_Y + r, 0.0),
                radius: r,
            }]
        }
        ShadowSubject::Cylinder => {
            let r = rng.range(0.44, 0.58);
            let h = rng.range(1.15, 1.48);
            vec![Primitive::Cylinder {
                base: Vec3::new(0.0, GROUND_Y, 0.0),
                height: h,
                radius: r,
            }]
        }
        ShadowSubject::Cluster => {
            let box_half = Vec3::new(0.48, 0.58, 0.46);
            let sphere_r = 0.44;
            let side = rng.sign();
            vec![
                Primitive::Box(Box::new(BoxGeom::new(
                    box_half,
                    Mat3::rot_y(rng.range(-0.8, 0.8)),
                    Vec3::new(-0.42 * side, GROUND_Y + box_half.y, -0.12),
                ))),
                Primitive::Sphere {
                    center: Vec3::new(0.52 * side, GROUND_Y + sphere_r, 0.28),
                    radius: sphere_r,
                },
            ]
        }
    };

    Instance {
        camera,
        light,
        primitives,
    }
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    alpha: f32,
) {
    draw_scene(p, ctx, inst, settings.style, true, alpha);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    // Wireframe + ground plane + 3D light arrow, zero shading!
    draw_scene(p, ctx, inst, ShadowStyle::TwoValue, false, 0.78);
}

pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    opts: CompareOptions,
) {
    draw_scene(p, ctx, inst, settings.style, true, opts.opacity);
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(
        0x7711_00AB,
        Settings {
            subject: ShadowSubject::Sphere,
            rig: LightRig::FrontThreeQuarter,
            style: ShadowStyle::TwoValue,
        },
    );
    draw_scene(p, ctx, &inst, ShadowStyle::TwoValue, true, 0.94);
}

fn draw_scene<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    style: ShadowStyle,
    shaded: bool,
    alpha: f32,
) {
    let scale = 0.76;
    let lw = ctx.stroke_width * 1.25;
    let ink = ctx.ink().with_alpha(alpha);
    let muted = ctx.ink().with_alpha(alpha * 0.4);

    // Subtle ground plane ellipse for spatial grounding.
    let mut ground = Vec::with_capacity(36);
    for i in 0..36 {
        let a = (i as f64 / 36.0) * TAU;
        if let Some(pt) = inst.camera.project(
            Vec3::new(a.cos() * 2.0, GROUND_Y, a.sin() * 1.8),
            ctx.rect,
            scale,
        ) {
            ground.push(pt);
        }
    }
    if ground.len() >= 3 {
        p.stroke(
            closed_poly(&ground),
            &dashed_stroke(lw * 0.75, lw * 3.0, lw * 3.0),
            muted,
        )
        .draw();
    }

    // Cast shadows on ground plane (painted first beneath primitives).
    if shaded {
        for prim in &inst.primitives {
            let shadow_pts = cast_shadow_polygon(prim, inst.light, inst.camera, ctx.rect, scale);
            if shadow_pts.len() >= 3 {
                p.fill(closed_poly(&shadow_pts), ctx.shadow_fill(alpha * 0.78))
                    .draw();
                p.stroke(
                    closed_poly(&shadow_pts),
                    &round_stroke(lw * 0.8),
                    ctx.colors.accent.with_alpha(alpha * 0.65),
                )
                .draw();
            }
        }
    }

    // Primitives back-to-front.
    let mut order: Vec<usize> = (0..inst.primitives.len()).collect();
    order.sort_by(|&a, &b| {
        let za = inst.camera.to_camera(prim_center(&inst.primitives[a])).z;
        let zb = inst.camera.to_camera(prim_center(&inst.primitives[b])).z;
        za.total_cmp(&zb)
    });

    for idx in order {
        match &inst.primitives[idx] {
            Primitive::Box(bx) => draw_lit_box(
                p,
                ctx,
                **bx,
                inst.camera,
                inst.light,
                style,
                shaded,
                scale,
                lw,
                alpha,
                ink,
            ),
            &Primitive::Sphere { center, radius } => draw_lit_sphere(
                p,
                ctx,
                center,
                radius,
                inst.camera,
                inst.light,
                style,
                shaded,
                scale,
                lw,
                alpha,
                ink,
            ),
            &Primitive::Cylinder {
                base,
                height,
                radius,
            } => draw_lit_cylinder(
                p,
                ctx,
                base,
                height,
                radius,
                inst.camera,
                inst.light,
                style,
                shaded,
                scale,
                lw,
                alpha,
                ink,
            ),
        }
    }

    // Always draw the 3D directional light arrow.
    draw_light_arrow(
        p,
        inst.camera,
        ctx.rect,
        scale,
        inst.light,
        GROUND_Y,
        ctx.colors.accent.with_alpha(alpha.max(0.75)),
        ctx.ink().with_alpha(0.55),
        lw,
    );
}

fn prim_center(prim: &Primitive) -> Vec3 {
    match prim {
        Primitive::Box(b) => b.center,
        Primitive::Sphere { center, .. } => *center,
        Primitive::Cylinder { base, height, .. } => *base + Vec3::new(0.0, *height * 0.5, 0.0),
    }
}

fn cast_shadow_polygon(
    prim: &Primitive,
    light: Vec3,
    cam: Camera,
    rect: xilem::kurbo::Rect,
    scale: f64,
) -> Vec<Point> {
    let mut samples = Vec::new();
    match prim {
        Primitive::Box(b) => samples.extend_from_slice(&b.corners),
        &Primitive::Sphere { center, radius } => {
            for i in 0..24 {
                let a = (i as f64 / 24.0) * TAU;
                // Sample equatorial & tilted circles to approximate sphere shadow hull.
                samples.push(center + Vec3::new(a.cos() * radius, 0.0, a.sin() * radius));
                samples.push(center + Vec3::new(a.cos() * radius, a.sin() * radius, 0.0));
                samples.push(center + Vec3::new(0.0, a.cos() * radius, a.sin() * radius));
            }
        }
        &Primitive::Cylinder {
            base,
            height,
            radius,
        } => {
            for i in 0..20 {
                let a = (i as f64 / 20.0) * TAU;
                let off = Vec3::new(a.cos() * radius, 0.0, a.sin() * radius);
                samples.push(base + off);
                samples.push(base + Vec3::new(0.0, height, 0.0) + off);
            }
        }
    }
    let projected: Vec<Point> = samples
        .into_iter()
        .filter_map(|v| project_to_ground(v, light, GROUND_Y))
        .filter_map(|g| cam.project(g, rect, scale))
        .collect();
    convex_hull_2d(&projected)
}

#[allow(clippy::too_many_arguments)]
fn draw_lit_box<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    bx: BoxGeom,
    cam: Camera,
    light: Vec3,
    style: ShadowStyle,
    shaded: bool,
    scale: f64,
    lw: f64,
    alpha: f32,
    ink: xilem::Color,
) {
    let eye = cam.eye_world();
    let mut pts = [Point::ZERO; 8];
    for (i, &c) in bx.corners.iter().enumerate() {
        let Some(pt) = cam.project(c, ctx.rect, scale) else {
            return;
        };
        pts[i] = pt;
    }
    let mut vis = [false; 6];
    for f in 0..6 {
        vis[f] = bx.face_visible(f, eye);
        if shaded && vis[f] {
            let ndl = bx.face_normal(f).dot(light);
            let value = quantize_light(ndl, style);
            let quad = [
                pts[BOX_FACES[f][0]],
                pts[BOX_FACES[f][1]],
                pts[BOX_FACES[f][2]],
                pts[BOX_FACES[f][3]],
            ];
            p.fill(closed_poly(&quad), ctx.shade_fill(value, alpha))
                .draw();
        }
    }
    for (e_idx, &(a, b)) in BOX_EDGES.iter().enumerate() {
        let (f0, f1) = crate::app::training::math3d::BOX_EDGE_FACES[e_idx];
        if vis[f0] || vis[f1] {
            p.stroke(Line::new(pts[a], pts[b]), &round_stroke(lw), ink)
                .draw();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_lit_sphere<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    center: Vec3,
    radius: f64,
    cam: Camera,
    light: Vec3,
    style: ShadowStyle,
    shaded: bool,
    scale: f64,
    lw: f64,
    alpha: f32,
    ink: xilem::Color,
) {
    let Some(c2) = cam.project(center, ctx.rect, scale) else {
        return;
    };
    let Some(edge) = cam.project(center + Vec3::X * radius, ctx.rect, scale) else {
        return;
    };
    let r2 = (edge.x - c2.x).abs().max(4.0);
    if shaded {
        // Fill full sphere with shadow tone, then paint lit hemisphere on top.
        p.fill(Circle::new(c2, r2), ctx.shade_fill(0.18, alpha))
            .draw();
        let (u, v) = {
            let r_ref = if light.dot(Vec3::Y).abs() < 0.85 {
                Vec3::Y
            } else {
                Vec3::X
            };
            let u = light.cross(r_ref).normalized();
            (u, light.cross(u).normalized())
        };
        // Approximate lit dome with layered latitude slices toward light.
        let rings = if style == ShadowStyle::ThreeValue {
            3
        } else {
            2
        };
        for band in 0..rings {
            let cutoff: f64 = if style == ShadowStyle::ThreeValue {
                match band {
                    0 => -0.05,
                    1 => 0.18,
                    _ => 0.55,
                }
            } else if band == 0 {
                0.0
            } else {
                0.28
            };
            let val = if style == ShadowStyle::ThreeValue {
                match band {
                    0 => 0.45,
                    1 => 0.78,
                    _ => 0.92,
                }
            } else if band == 0 {
                0.86
            } else {
                0.92
            };
            let mut dome = Vec::with_capacity(48);
            let lat_r = (1.0 - cutoff * cutoff).max(0.0).sqrt() * radius;
            for i in 0..48 {
                let a = (i as f64 / 48.0) * TAU;
                let world = center
                    + light * (cutoff * radius)
                    + u * (a.cos() * lat_r)
                    + v * (a.sin() * lat_r);
                if let Some(pt) = cam.project(world, ctx.rect, scale) {
                    dome.push(pt);
                }
            }
            if dome.len() >= 3 {
                p.fill(closed_poly(&dome), ctx.shade_fill(val, alpha * 0.9))
                    .draw();
            }
        }
        // Crisp terminator curve in accent color, split into contiguous
        // camera-facing segments so hidden arcs never bridge across the sphere.
        let eye = cam.eye_world();
        let accent = ctx.colors.accent.with_alpha(alpha * 0.9);
        let term_stroke = round_stroke(lw * 1.1);
        let mut segment = Vec::new();
        for i in 0..=48 {
            let a = (i as f64 / 48.0) * TAU;
            let n = u * a.cos() + v * a.sin();
            let world = center + n * radius;
            let view = (eye - world).normalized();
            if n.dot(view) >= -0.02
                && let Some(pt) = cam.project(world, ctx.rect, scale)
            {
                segment.push(pt);
            } else if segment.len() >= 2 {
                p.stroke(open_poly(&segment), &term_stroke, accent).draw();
                segment.clear();
            } else {
                segment.clear();
            }
        }
        if segment.len() >= 2 {
            p.stroke(open_poly(&segment), &term_stroke, accent).draw();
        }
    }
    p.stroke(Circle::new(c2, r2), &round_stroke(lw), ink).draw();
}

#[allow(clippy::too_many_arguments)]
fn draw_lit_cylinder<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    base: Vec3,
    height: f64,
    radius: f64,
    cam: Camera,
    light: Vec3,
    style: ShadowStyle,
    shaded: bool,
    scale: f64,
    lw: f64,
    alpha: f32,
    ink: xilem::Color,
) {
    let steps = 28;
    let top_c = base + Vec3::new(0.0, height, 0.0);
    let mut bot = Vec::with_capacity(steps);
    let mut top = Vec::with_capacity(steps);
    for i in 0..steps {
        let a = (i as f64 / steps as f64) * TAU;
        let off = Vec3::new(a.cos() * radius, 0.0, a.sin() * radius);
        if let (Some(pb), Some(pt)) = (
            cam.project(base + off, ctx.rect, scale),
            cam.project(top_c + off, ctx.rect, scale),
        ) {
            bot.push(pb);
            top.push(pt);
        }
    }
    if bot.len() != steps || top.len() != steps {
        return;
    }
    if shaded {
        // Draw visible side strips with Lambertian value.
        for i in 0..steps {
            let j = (i + 1) % steps;
            let mid_a = ((i as f64 + 0.5) / steps as f64) * TAU;
            let normal = Vec3::new(mid_a.cos(), 0.0, mid_a.sin());
            if normal.z <= -0.05 {
                continue;
            }
            let val = quantize_light(normal.dot(light), style);
            let strip = closed_poly(&[bot[i], bot[j], top[j], top[i]]);
            p.fill(&strip, ctx.shade_fill(val, alpha)).draw();
        }
        let top_val = quantize_light(Vec3::Y.dot(light), style);
        p.fill(closed_poly(&top), ctx.shade_fill(top_val, alpha))
            .draw();
    }
    p.stroke(closed_poly(&top), &round_stroke(lw), ink).draw();
    p.stroke(closed_poly(&bot), &round_stroke(lw * 0.85), ink)
        .draw();
    // Outer left/right edges.
    let (mut min_i, mut max_i) = (0, 0);
    for i in 1..steps {
        if bot[i].x < bot[min_i].x {
            min_i = i;
        }
        if bot[i].x > bot[max_i].x {
            max_i = i;
        }
    }
    p.stroke(Line::new(bot[min_i], top[min_i]), &round_stroke(lw), ink)
        .draw();
    p.stroke(Line::new(bot[max_i], top[max_i]), &round_stroke(lw), ink)
        .draw();
}

fn quantize_light(ndl: f64, style: ShadowStyle) -> f64 {
    match style {
        ShadowStyle::TwoValue => {
            if ndl > 0.08 {
                0.86
            } else {
                0.20
            }
        }
        ShadowStyle::ThreeValue => {
            if ndl > 0.42 {
                0.90
            } else if ndl > 0.02 {
                0.56
            } else {
                0.18
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadows_light_always_normalized_and_elevated() {
        for rig in [
            LightRig::FrontThreeQuarter,
            LightRig::Dramatic,
            LightRig::Free,
        ] {
            for seed in 0..80 {
                let inst = generate(
                    seed,
                    Settings {
                        subject: ShadowSubject::Cluster,
                        rig,
                        style: ShadowStyle::TwoValue,
                    },
                );
                assert!((inst.light.len() - 1.0).abs() < 1e-6);
                assert!(inst.light.y >= 0.30);
            }
        }
    }
}
