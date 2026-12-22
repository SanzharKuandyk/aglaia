//! Ellipses, Cylinders & Bent Limbs: foreshortened planes, cylinders with
//! degree-shifting caps and hinged two-segment foreshortened limbs.

use std::f64::consts::TAU;

use xilem::{
    kurbo::{Circle, Line, Point, Rect},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{Camera, Mat3, Vec3, closed_poly, dashed_stroke, open_poly, round_stroke},
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EllipsePreset {
    #[default]
    InQuad,
    Cylinder,
    BentLimb,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Foreshortening {
    #[default]
    Mixed,
    Extreme,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub preset: EllipsePreset,
    pub foreshortening: Foreshortening,
    pub show_minor_axis: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Segment {
    pub start: Vec3,
    pub end: Vec3,
    pub r_start: f64,
    pub r_end: f64,
    pub u: Vec3,
    pub v: Vec3,
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub camera: Camera,
    pub preset: EllipsePreset,
    pub segments: Vec<Segment>,
}

fn basis_for_axis(axis: Vec3) -> (Vec3, Vec3) {
    let dir = axis.normalized();
    let ref_v = if dir.dot(Vec3::Y).abs() < 0.85 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let u = dir.cross(ref_v).normalized();
    let v = dir.cross(u).normalized();
    (u, v)
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0xE111_0003);
    let camera = match settings.foreshortening {
        Foreshortening::Mixed => Camera::new(5.0, 0.58),
        Foreshortening::Extreme => Camera::new(3.6, 0.92),
    };

    for _ in 0..32 {
        let segments = match settings.preset {
            EllipsePreset::InQuad => {
                let yaw = rng.range(-1.25, 1.25);
                let pitch = rng.range(-1.1, 1.1);
                let roll = rng.range(-0.9, 0.9);
                let rot = Mat3::from_euler(yaw, pitch, roll);
                let normal = rot.cz.normalized();
                if normal.z.abs() < 0.16 {
                    continue;
                }
                let r = rng.range(0.75, 1.0);
                vec![Segment {
                    start: Vec3::ZERO,
                    end: normal * 0.45,
                    r_start: r,
                    r_end: r,
                    u: rot.cx.normalized(),
                    v: rot.cy.normalized(),
                }]
            }
            EllipsePreset::Cylinder => {
                let z_bias = if settings.foreshortening == Foreshortening::Extreme {
                    rng.range(0.55, 0.88) * rng.sign()
                } else {
                    rng.range(-0.72, 0.72)
                };
                let dir =
                    Vec3::new(rng.range(-0.85, 0.85), rng.range(-0.85, 0.85), z_bias).normalized();
                let half_len = rng.range(0.75, 1.15);
                let radius = rng.range(0.38, 0.58);
                let (u, v) = basis_for_axis(dir);
                vec![Segment {
                    start: -dir * half_len,
                    end: dir * half_len,
                    r_start: radius,
                    r_end: radius * rng.range(0.84, 1.0),
                    u,
                    v,
                }]
            }
            EllipsePreset::BentLimb => {
                // Upper limb (wider) + forearm/shin (tapered) hinged at realistic angle.
                let dir1 = Vec3::new(
                    rng.range(-0.75, 0.75),
                    rng.range(-0.65, 0.75),
                    if settings.foreshortening == Foreshortening::Extreme {
                        rng.range(0.42, 0.82) * rng.sign()
                    } else {
                        rng.range(-0.65, 0.65)
                    },
                )
                .normalized();
                let bend_axis = basis_for_axis(dir1).0;
                let bend_angle = rng.range(0.45, 2.05) * rng.sign();
                let dir2 = Mat3::from_axis_angle(bend_axis, bend_angle)
                    .mul_vec(dir1)
                    .normalized();
                let len1 = 0.96;
                let len2 = 0.90;
                let mid = Vec3::new(0.0, 0.0, 0.15);
                let start1 = mid - dir1 * len1;
                let end2 = mid + dir2 * len2;
                let shift = (start1 + mid + end2) * (-1.0 / 3.0);
                let (u1, v1) = basis_for_axis(dir1);
                let (u2, v2) = basis_for_axis(dir2);
                vec![
                    Segment {
                        start: start1 + shift,
                        end: mid + shift,
                        r_start: 0.34,
                        r_end: 0.27,
                        u: u1,
                        v: v1,
                    },
                    Segment {
                        start: mid + shift,
                        end: end2 + shift,
                        r_start: 0.25,
                        r_end: 0.18,
                        u: u2,
                        v: v2,
                    },
                ]
            }
        };

        let unit = Rect::new(0.0, 0.0, 100.0, 100.0);
        if segments.iter().all(|s| {
            camera.project(s.start, unit, 0.82).is_some()
                && camera.project(s.end, unit, 0.82).is_some()
        }) {
            return Instance {
                camera,
                preset: settings.preset,
                segments,
            };
        }
    }

    let (u, v) = basis_for_axis(Vec3::new(0.4, 0.6, 0.5));
    Instance {
        camera,
        preset: settings.preset,
        segments: vec![Segment {
            start: Vec3::new(-0.4, -0.6, -0.5),
            end: Vec3::new(0.4, 0.6, 0.5),
            r_start: 0.45,
            r_end: 0.45,
            u,
            v,
        }],
    }
}

fn project_ring(
    cam: Camera,
    center: Vec3,
    u: Vec3,
    v: Vec3,
    radius: f64,
    rect: Rect,
    scale: f64,
) -> Vec<Point> {
    let steps = 48;
    let mut pts = Vec::with_capacity(steps);
    for i in 0..steps {
        let a = (i as f64 / steps as f64) * TAU;
        let world = center + u * (a.cos() * radius) + v * (a.sin() * radius);
        if let Some(pt) = cam.project(world, rect, scale) {
            pts.push(pt);
        }
    }
    pts
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    alpha: f32,
) {
    draw_full(p, ctx, inst, settings.show_minor_axis, alpha, false);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
) {
    let scale = 0.82;
    let lw = ctx.stroke_width * 1.3;
    let ink = ctx.ink().with_alpha(0.68);
    let accent = ctx.colors.accent.with_alpha(0.8);

    match inst.preset {
        EllipsePreset::InQuad => {
            let s = inst.segments[0];
            draw_quad(p, inst.camera, s, ctx.rect, scale, lw, ink);
            if settings.show_minor_axis {
                draw_minor_axis(p, inst.camera, s, ctx.rect, scale, lw, accent);
            }
        }
        EllipsePreset::Cylinder | EllipsePreset::BentLimb => {
            for s in &inst.segments {
                if let (Some(a), Some(b)) = (
                    inst.camera.project(s.start, ctx.rect, scale),
                    inst.camera.project(s.end, ctx.rect, scale),
                ) {
                    p.stroke(Line::new(a, b), &round_stroke(lw * 1.15), ink)
                        .draw();
                    p.fill(Circle::new(a, lw * 2.0), accent).draw();
                    p.fill(Circle::new(b, lw * 2.0), accent).draw();
                }
            }
            if settings.show_minor_axis {
                for s in &inst.segments {
                    draw_radius_ticks(p, inst.camera, *s, ctx.rect, scale, lw, accent);
                }
            }
        }
    }
}

pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    _settings: Settings,
    opts: CompareOptions,
) {
    draw_full(p, ctx, inst, opts.show_construction, opts.opacity, true);
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(
        0x5522_0091,
        Settings {
            preset: EllipsePreset::Cylinder,
            foreshortening: Foreshortening::Mixed,
            show_minor_axis: true,
        },
    );
    draw_full(p, ctx, &inst, true, 0.94, false);
}

fn draw_quad<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    cam: Camera,
    s: Segment,
    rect: Rect,
    scale: f64,
    lw: f64,
    color: xilem::Color,
) {
    let r = s.r_start;
    let corners = [
        s.start - s.u * r - s.v * r,
        s.start + s.u * r - s.v * r,
        s.start + s.u * r + s.v * r,
        s.start - s.u * r + s.v * r,
    ];
    let pts: Vec<Point> = corners
        .iter()
        .filter_map(|&c| cam.project(c, rect, scale))
        .collect();
    if pts.len() == 4 {
        p.stroke(closed_poly(&pts), &round_stroke(lw), color).draw();
    }
}

fn draw_minor_axis<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    cam: Camera,
    s: Segment,
    rect: Rect,
    scale: f64,
    lw: f64,
    color: xilem::Color,
) {
    let normal = (s.end - s.start).normalized();
    if let (Some(a), Some(b)) = (
        cam.project(s.start - normal * 0.45, rect, scale),
        cam.project(s.start + normal * 0.45, rect, scale),
    ) {
        p.stroke(
            Line::new(a, b),
            &dashed_stroke(lw * 0.95, lw * 2.5, lw * 2.0),
            color,
        )
        .draw();
    }
}

fn draw_radius_ticks<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    cam: Camera,
    s: Segment,
    rect: Rect,
    scale: f64,
    lw: f64,
    color: xilem::Color,
) {
    for (center, r) in [(s.start, s.r_start), (s.end, s.r_end)] {
        if let (Some(a), Some(b)) = (
            cam.project(center - s.u * r, rect, scale),
            cam.project(center + s.u * r, rect, scale),
        ) {
            p.stroke(Line::new(a, b), &round_stroke(lw * 0.8), color)
                .draw();
        }
    }
}

fn draw_full<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    show_axis: bool,
    alpha: f32,
    accent_wire: bool,
) {
    let scale = 0.82;
    let lw = ctx.stroke_width * 1.3;
    let wire = if accent_wire {
        ctx.guide_accent(alpha)
    } else {
        ctx.ink().with_alpha(alpha)
    };
    let guide = ctx.guide_accent(alpha * 0.72);

    if inst.preset == EllipsePreset::InQuad {
        let s = inst.segments[0];
        draw_quad(
            p,
            inst.camera,
            s,
            ctx.rect,
            scale,
            lw * 0.85,
            wire.with_alpha(alpha * 0.55),
        );
        let ring = project_ring(inst.camera, s.start, s.u, s.v, s.r_start, ctx.rect, scale);
        if ring.len() >= 3 {
            p.stroke(closed_poly(&ring), &round_stroke(lw * 1.2), wire)
                .draw();
        }
        if show_axis {
            draw_minor_axis(p, inst.camera, s, ctx.rect, scale, lw, guide);
            if let Some(c) = inst.camera.project(s.start, ctx.rect, scale) {
                p.fill(Circle::new(c, lw * 1.8), guide).draw();
            }
        }
        return;
    }

    // Painter's sort segments back-to-front by midpoint depth.
    let mut order: Vec<usize> = (0..inst.segments.len()).collect();
    order.sort_by(|&a, &b| {
        let ma = (inst.segments[a].start + inst.segments[a].end) * 0.5;
        let mb = (inst.segments[b].start + inst.segments[b].end) * 0.5;
        inst.camera
            .to_camera(ma)
            .z
            .total_cmp(&inst.camera.to_camera(mb).z)
    });

    for idx in order {
        let s = inst.segments[idx];
        let ring_a = project_ring(inst.camera, s.start, s.u, s.v, s.r_start, ctx.rect, scale);
        let ring_b = project_ring(inst.camera, s.end, s.u, s.v, s.r_end, ctx.rect, scale);
        if ring_a.len() < 4 || ring_b.len() < 4 {
            continue;
        }
        // Find outermost hull tangent edges between ring_a and ring_b.
        if let (Some(ca), Some(cb)) = (
            inst.camera.project(s.start, ctx.rect, scale),
            inst.camera.project(s.end, ctx.rect, scale),
        ) {
            let axis2 = cb - ca;
            let perp = if axis2.hypot() > 1e-3 {
                xilem::kurbo::Vec2::new(-axis2.y, axis2.x) / axis2.hypot()
            } else {
                xilem::kurbo::Vec2::new(1.0, 0.0)
            };
            let extrema = |ring: &[Point], center: Point| -> (Point, Point) {
                let mut min_p = ring[0];
                let mut max_p = ring[0];
                let mut min_d = f64::INFINITY;
                let mut max_d = f64::NEG_INFINITY;
                for &pt in ring {
                    let d = (pt - center).dot(perp);
                    if d < min_d {
                        min_d = d;
                        min_p = pt;
                    }
                    if d > max_d {
                        max_d = d;
                        max_p = pt;
                    }
                }
                (min_p, max_p)
            };
            let (a_lo, a_hi) = extrema(&ring_a, ca);
            let (b_lo, b_hi) = extrema(&ring_b, cb);
            if !accent_wire {
                let body = closed_poly(&[a_lo, b_lo, b_hi, a_hi]);
                p.fill(&body, ctx.shade_fill(0.58, alpha * 0.72)).draw();
            }
            p.stroke(Line::new(a_lo, b_lo), &round_stroke(lw * 1.15), wire)
                .draw();
            p.stroke(Line::new(a_hi, b_hi), &round_stroke(lw * 1.15), wire)
                .draw();
            if show_axis {
                p.stroke(
                    Line::new(ca, cb),
                    &dashed_stroke(lw * 0.85, lw * 2.8, lw * 2.4),
                    guide,
                )
                .draw();
            }
        }
        // Draw mid-slice degree shift ring for clearer foreshortening cue.
        let mid = (s.start + s.end) * 0.5;
        let mid_r = (s.r_start + s.r_end) * 0.5;
        let ring_m = project_ring(inst.camera, mid, s.u, s.v, mid_r, ctx.rect, scale);
        if ring_m.len() >= 3 {
            p.stroke(
                open_poly(&ring_m),
                &dashed_stroke(lw * 0.75, lw * 2.4, lw * 2.4),
                wire.with_alpha(alpha * 0.48),
            )
            .draw();
        }
        p.stroke(closed_poly(&ring_a), &round_stroke(lw), wire)
            .draw();
        p.stroke(closed_poly(&ring_b), &round_stroke(lw), wire)
            .draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipses_all_presets_stay_finite_and_connected() {
        for preset in [
            EllipsePreset::InQuad,
            EllipsePreset::Cylinder,
            EllipsePreset::BentLimb,
        ] {
            for seed in 0..80 {
                let inst = generate(
                    seed,
                    Settings {
                        preset,
                        foreshortening: Foreshortening::Mixed,
                        show_minor_axis: true,
                    },
                );
                if preset == EllipsePreset::BentLimb {
                    assert_eq!(inst.segments.len(), 2);
                    assert!((inst.segments[0].end - inst.segments[1].start).len() < 1e-6);
                }
            }
        }
    }
}
