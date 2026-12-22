//! Head Tilt & Landmark Placement (Loomis / Asaro-lite): cranium sphere,
//! side plane slices, jaw wedge and wrapped brow/eye/nose/mouth arcs.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use xilem::{
    kurbo::{Circle, Line, Point},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{Camera, Mat3, Vec3, closed_poly, dashed_stroke, open_poly, round_stroke},
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HeadStyle {
    #[default]
    Standard,
    Stylized,
    Varied,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TiltRange {
    #[default]
    Gentle,
    Dynamic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HeadDetail {
    #[default]
    Loomis,
    Planes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub style: HeadStyle,
    pub tilt: TiltRange,
    pub detail: HeadDetail,
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub camera: Camera,
    pub rot: Mat3,
    pub yaw: f64,
    pub cranium_rx: f64,
    pub cranium_ry: f64,
    pub cranium_rz: f64,
    pub jaw_drop: f64,
    pub jaw_width: f64,
    pub brow_y: f64,
    pub eye_y: f64,
    pub nose_y: f64,
    pub mouth_y: f64,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0x4EAD_0002);
    let (max_yaw, max_pitch, max_roll) = match settings.tilt {
        TiltRange::Gentle => (0.55, 0.34, 0.20),
        TiltRange::Dynamic => (1.18, 0.65, 0.42),
    };
    let yaw = rng.range(-max_yaw, max_yaw);
    let pitch = rng.range(-max_pitch, max_pitch);
    let roll = rng.range(-max_roll, max_roll);
    let rot = Mat3::from_euler(yaw, pitch, roll);

    let (cranium_rx, cranium_ry, cranium_rz, jaw_drop, jaw_width, brow_y, eye_y, nose_y, mouth_y) =
        match settings.style {
            HeadStyle::Standard => (0.76, 0.82, 0.82, 0.96, 0.44, 0.08, -0.06, -0.36, -0.62),
            HeadStyle::Stylized => (0.80, 0.84, 0.80, 0.82, 0.36, 0.04, -0.10, -0.38, -0.58),
            HeadStyle::Varied => (
                rng.range(0.70, 0.84),
                rng.range(0.78, 0.88),
                rng.range(0.76, 0.86),
                rng.range(0.76, 1.06),
                rng.range(0.32, 0.50),
                rng.range(0.02, 0.12),
                rng.range(-0.12, -0.04),
                rng.range(-0.42, -0.32),
                rng.range(-0.68, -0.54),
            ),
        };

    Instance {
        camera: Camera::new(5.2, 0.54),
        rot,
        yaw,
        cranium_rx,
        cranium_ry,
        cranium_rz,
        jaw_drop,
        jaw_width,
        brow_y,
        eye_y,
        nose_y,
        mouth_y,
    }
}

fn head_point(inst: &Instance, local: Vec3) -> Vec3 {
    inst.rot.mul_vec(local) + Vec3::new(0.0, 0.18, 0.0)
}

fn is_front(inst: &Instance, local_normal: Vec3) -> bool {
    let n = inst.rot.mul_vec(local_normal).normalized();
    n.z > -0.06
}

fn project_head(inst: &Instance, local: Vec3, ctx: PaintCtx, scale: f64) -> Option<Point> {
    inst.camera
        .project(head_point(inst, local), ctx.rect, scale)
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    alpha: f32,
) {
    draw_silhouette(p, ctx, inst, 0.84, alpha, true);
    draw_landmarks(p, ctx, inst, settings.detail, 0.84, alpha, false);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    // Only outer silhouette + subtle crown dot so the artist places all feature lines.
    draw_silhouette(p, ctx, inst, 0.84, 0.58, false);
    if let Some(crown) = project_head(inst, Vec3::new(0.0, inst.cranium_ry, 0.0), ctx, 0.84) {
        p.fill(
            Circle::new(crown, ctx.stroke_width * 2.1),
            ctx.colors.accent.with_alpha(0.65),
        )
        .draw();
    }
}

pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    opts: CompareOptions,
) {
    draw_silhouette(p, ctx, inst, 0.84, opts.opacity * 0.72, false);
    draw_landmarks(p, ctx, inst, settings.detail, 0.84, opts.opacity, true);
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(0x004A_91E2, Settings::default());
    draw_silhouette(p, ctx, &inst, 0.88, 0.92, true);
    draw_landmarks(p, ctx, &inst, HeadDetail::Loomis, 0.88, 0.92, false);
}

fn draw_silhouette<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    scale: f64,
    alpha: f32,
    fill_base: bool,
) {
    let lw = ctx.stroke_width * 1.4;
    let ink = ctx.ink().with_alpha(alpha);
    // Project silhouette circle of cranium in view-aligned plane.
    let mut cranium_pts = Vec::with_capacity(48);
    let r = (inst.cranium_rx + inst.cranium_ry) * 0.5;
    for i in 0..48 {
        let a = (i as f64 / 48.0) * TAU;
        let v = Vec3::new(a.cos() * r, a.sin() * inst.cranium_ry + 0.18, 0.0);
        if let Some(pt) = inst.camera.project(v, ctx.rect, scale) {
            cranium_pts.push(pt);
        }
    }
    if fill_base && cranium_pts.len() >= 3 {
        p.fill(
            closed_poly(&cranium_pts),
            ctx.shade_fill(0.72, alpha * 0.85),
        )
        .draw();
    }
    if cranium_pts.len() >= 3 {
        p.stroke(closed_poly(&cranium_pts), &round_stroke(lw), ink)
            .draw();
    }

    // Anchor left/right jaw hinge points on the rotated head's apparent side-tangent
    // so the jaw never detaches or cuts inside the cranium sphere under yaw/pitch/roll.
    let cranium_center = Vec3::new(0.0, 0.18, 0.0);
    let r = (inst.cranium_rx + inst.cranium_ry) * 0.5;
    let left_anchor = cranium_center + Vec3::new(-r * 0.96, -inst.cranium_ry * 0.24, 0.0);
    let right_anchor = cranium_center + Vec3::new(r * 0.96, -inst.cranium_ry * 0.24, 0.0);
    let jaw_local = [
        Vec3::new(-inst.jaw_width * 1.12, -inst.jaw_drop * 0.60, 0.24),
        Vec3::new(-inst.jaw_width * 0.56, -inst.jaw_drop * 0.88, 0.50),
        Vec3::new(0.0, -inst.jaw_drop, 0.60),
        Vec3::new(inst.jaw_width * 0.56, -inst.jaw_drop * 0.88, 0.50),
        Vec3::new(inst.jaw_width * 1.12, -inst.jaw_drop * 0.60, 0.24),
    ];
    let mut jaw_pts = Vec::with_capacity(jaw_local.len() + 2);
    if let Some(la) = inst.camera.project(left_anchor, ctx.rect, scale) {
        jaw_pts.push(la);
    }
    for &v in &jaw_local {
        if let Some(pt) = project_head(inst, v, ctx, scale) {
            jaw_pts.push(pt);
        }
    }
    if let Some(ra) = inst.camera.project(right_anchor, ctx.rect, scale) {
        jaw_pts.push(ra);
    }
    if fill_base && jaw_pts.len() >= 3 {
        p.fill(closed_poly(&jaw_pts), ctx.shade_fill(0.66, alpha * 0.82))
            .draw();
    }
    if jaw_pts.len() >= 2 {
        p.stroke(open_poly(&jaw_pts), &round_stroke(lw), ink).draw();
    }
}

fn draw_landmarks<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    detail: HeadDetail,
    scale: f64,
    alpha: f32,
    accent_all: bool,
) {
    let lw = ctx.stroke_width * 1.15;
    let primary = if accent_all {
        ctx.guide_accent(alpha)
    } else {
        ctx.guide_accent(alpha * 0.9)
    };
    let secondary = if accent_all {
        ctx.guide_accent(alpha * 0.72)
    } else {
        ctx.ink().with_alpha(alpha * 0.68)
    };

    // Front vertical centerline from crown down over brow to chin.
    let mut center_pts = Vec::with_capacity(28);
    for i in 0..=20 {
        let phi = FRAC_PI_2 - (i as f64 / 20.0) * (PI * 0.62);
        let local = Vec3::new(
            0.0,
            phi.sin() * inst.cranium_ry,
            phi.cos() * inst.cranium_rz,
        );
        if is_front(inst, local)
            && let Some(pt) = project_head(inst, local, ctx, scale)
        {
            center_pts.push(pt);
        }
    }
    if let Some(chin) = project_head(inst, Vec3::new(0.0, -inst.jaw_drop, 0.64), ctx, scale) {
        center_pts.push(chin);
    }
    if center_pts.len() >= 2 {
        p.stroke(open_poly(&center_pts), &round_stroke(lw * 1.15), primary)
            .draw();
    }

    // Wrapped horizontal feature bands (brow, eye, nose, mouth).
    let bands = [
        (inst.brow_y, primary, 1.1),
        (inst.eye_y, secondary, 0.95),
        (inst.nose_y, primary, 1.0),
        (inst.mouth_y, secondary, 0.85),
    ];
    for (y, col, w_mult) in bands {
        let mut pts = Vec::with_capacity(25);
        let lat_ratio = (y / inst.cranium_ry).clamp(-0.92, 0.92);
        let band_r = (1.0 - lat_ratio * lat_ratio).max(0.18).sqrt();
        let rx = if y < -0.2 {
            inst.cranium_rx * 0.72 * band_r + inst.jaw_width * 0.35
        } else {
            inst.cranium_rx * band_r
        };
        let rz = if y < -0.2 {
            0.66
        } else {
            inst.cranium_rz * band_r
        };
        for i in 0..=24 {
            let theta = -FRAC_PI_2 * 0.92 + (i as f64 / 24.0) * (PI * 0.92);
            let local = Vec3::new(theta.sin() * rx, y, theta.cos() * rz);
            if is_front(inst, Vec3::new(theta.sin(), 0.0, theta.cos()))
                && let Some(pt) = project_head(inst, local, ctx, scale)
            {
                pts.push(pt);
            }
        }
        if pts.len() >= 2 {
            p.stroke(open_poly(&pts), &round_stroke(lw * w_mult), col)
                .draw();
        }
    }

    // Side-plane Loomis oval on whichever side faces the viewer.
    let side_sign = if inst.yaw >= 0.0 { -1.0 } else { 1.0 };
    let side_x = side_sign * inst.cranium_rx * 0.68;
    let side_r = inst.cranium_ry * 0.64;
    let mut oval = Vec::with_capacity(32);
    for i in 0..32 {
        let a = (i as f64 / 32.0) * TAU;
        let local = Vec3::new(side_x, a.sin() * side_r, a.cos() * side_r);
        if let Some(pt) = project_head(inst, local, ctx, scale) {
            oval.push(pt);
        }
    }
    if oval.len() >= 3 {
        p.stroke(
            closed_poly(&oval),
            &dashed_stroke(lw * 0.9, lw * 2.8, lw * 2.2),
            secondary,
        )
        .draw();
        // Side-plane crosshair (ear sits in lower-back quadrant).
        if let (Some(t), Some(b), Some(f), Some(bk)) = (
            project_head(inst, Vec3::new(side_x, side_r, 0.0), ctx, scale),
            project_head(inst, Vec3::new(side_x, -side_r, 0.0), ctx, scale),
            project_head(inst, Vec3::new(side_x, 0.0, side_r), ctx, scale),
            project_head(inst, Vec3::new(side_x, 0.0, -side_r), ctx, scale),
        ) {
            p.stroke(Line::new(t, b), &round_stroke(lw * 0.75), secondary)
                .draw();
            p.stroke(Line::new(f, bk), &round_stroke(lw * 0.75), secondary)
                .draw();
        }
    }

    if detail == HeadDetail::Planes {
        // Simplified nose bridge wedge + brow/cheek plane break.
        let brow_l = Vec3::new(-0.34, inst.brow_y, 0.66);
        let brow_r = Vec3::new(0.34, inst.brow_y, 0.66);
        let cheek_l = Vec3::new(-0.48, inst.nose_y, 0.50);
        let cheek_r = Vec3::new(0.48, inst.nose_y, 0.50);
        let nose_tip = Vec3::new(0.0, inst.nose_y + 0.04, 0.86);
        let nose_top = Vec3::new(0.0, inst.brow_y, 0.76);
        let segs = [
            (brow_l, cheek_l),
            (brow_r, cheek_r),
            (nose_top, nose_tip),
            (nose_tip, Vec3::new(0.0, inst.nose_y - 0.05, 0.66)),
        ];
        for (a, b) in segs {
            if let (Some(pa), Some(pb)) = (
                project_head(inst, a, ctx, scale),
                project_head(inst, b, ctx, scale),
            ) {
                p.stroke(Line::new(pa, pb), &round_stroke(lw * 0.9), primary)
                    .draw();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_landmarks_vertical_order_holds() {
        let rect = xilem::kurbo::Rect::new(0.0, 0.0, 800.0, 600.0);
        for style in [HeadStyle::Standard, HeadStyle::Stylized, HeadStyle::Varied] {
            for seed in 0..100 {
                let inst = generate(
                    seed,
                    Settings {
                        style,
                        tilt: TiltRange::Gentle,
                        detail: HeadDetail::Planes,
                    },
                );
                assert!(inst.brow_y > inst.eye_y);
                assert!(inst.eye_y > inst.nose_y);
                assert!(inst.nose_y > inst.mouth_y);
                let chin = inst
                    .camera
                    .project(
                        head_point(&inst, Vec3::new(0.0, -inst.jaw_drop, 0.64)),
                        rect,
                        0.84,
                    )
                    .unwrap();
                assert!(chin.x.is_finite() && chin.y.is_finite());
            }
        }
    }
}
