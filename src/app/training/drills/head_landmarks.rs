//! Head Tilt & Landmark Placement (exact Loomis thirds): perspective-exact
//! sphere silhouette, Pythagorean-fitted shaved side-plane oval with temporal
//! cross and ear quadrant, hairline / brow / nose / chin equal-thirds guides,
//! and edge-connected jaw & neck grounding.

use std::f64::consts::{FRAC_PI_2, TAU};

use xilem::{
    Color,
    kurbo::{Circle, Line, Point, Rect},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{
        Camera, Mat3, Vec3, closed_poly, convex_hull_2d, dashed_stroke, open_poly, round_stroke,
    },
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

const HEAD_OFFSET: Vec3 = Vec3::new(0.0, 0.22, 0.0);
const SIDE_OVAL_RATIO: f64 = 0.66;
const HEAD_SCALE: f64 = 0.78;

// Calm, high-contrast guide palette (kept legible on both white paper and dark panel).
const AXIS_AMBER: Color = Color::from_rgb8(216, 168, 86);
const SLICE_CYAN: Color = Color::from_rgb8(76, 184, 210);
const JAW_CORAL: Color = Color::from_rgb8(214, 122, 102);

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LoomisStep {
    Sphere = 1,
    Slice = 2,
    Brow = 3,
    Jaw = 4,
    #[default]
    Full = 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub style: HeadStyle,
    pub tilt: TiltRange,
    pub detail: HeadDetail,
    pub step: LoomisStep,
    pub show_neck: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            style: HeadStyle::Standard,
            tilt: TiltRange::Gentle,
            detail: HeadDetail::Loomis,
            step: LoomisStep::Full,
            show_neck: true,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub camera: Camera,
    pub rot: Mat3,
    pub radius: f64,
    pub side_r: f64,
    pub slice_x: f64,
    pub jaw_drop: f64,
    pub jaw_width: f64,
    pub hairline_y: f64,
    pub brow_y: f64,
    pub eye_y: f64,
    pub nose_y: f64,
    pub mouth_y: f64,
}

impl Instance {
    /// Side of the head facing the viewer (`+1.0` = local +X, `-1.0` = local -X).
    fn visible_side(&self) -> f64 {
        if self.rot.mul_vec(Vec3::X).z >= 0.0 {
            1.0
        } else {
            -1.0
        }
    }

    /// Point on the left (`side = -1`) or right (`side = +1`) front-face boundary
    /// for a height `y` in `[brow_y, -jaw_drop]`. Guarantees lower-face arcs touch
    /// both face edges cleanly with no floating endpoints.
    fn face_edge(&self, side: f64, y: f64) -> Vec3 {
        let temple = Vec3::new(side * self.slice_x, self.brow_y, self.side_r);
        let cheek = Vec3::new(side * self.slice_x * 0.90, self.nose_y, self.side_r * 0.62);
        let chin_corner = self.chin_corner(side);
        if y >= self.nose_y {
            let t = ((self.brow_y - y) / (self.brow_y - self.nose_y).max(1e-4)).clamp(0.0, 1.0);
            temple.lerp(cheek, t)
        } else {
            let t = ((self.nose_y - y) / (self.nose_y + self.jaw_drop).max(1e-4)).clamp(0.0, 1.0);
            cheek.lerp(chin_corner, t)
        }
    }

    /// Subtle beveled chin corners so the jawline never collapses into a sharp triangle.
    fn chin_corner(&self, side: f64) -> Vec3 {
        let half = self.jaw_width * 0.28;
        Vec3::new(side * half, -self.jaw_drop, self.radius * 0.76)
    }

    /// Point along the front vertical centerline for a height `y` in `[brow_y, -jaw_drop]`.
    fn face_center(&self, y: f64) -> Vec3 {
        let brow = Vec3::new(0.0, self.brow_y, self.radius);
        let nose = Vec3::new(0.0, self.nose_y, self.radius * 0.88);
        let chin = Vec3::new(0.0, -self.jaw_drop, self.radius * 0.78);
        if y >= self.nose_y {
            let t = ((self.brow_y - y) / (self.brow_y - self.nose_y).max(1e-4)).clamp(0.0, 1.0);
            brow.lerp(nose, t)
        } else {
            let t = ((self.nose_y - y) / (self.nose_y + self.jaw_drop).max(1e-4)).clamp(0.0, 1.0);
            nose.lerp(chin, t)
        }
    }

    /// Jaw corner (gonion) directly below the back-bottom rim of the shaved side oval.
    fn jaw_gonion(&self, side: f64) -> Vec3 {
        Vec3::new(
            side * self.jaw_width,
            -self.jaw_drop * 0.74,
            -self.side_r * 0.06,
        )
    }

    /// Anchor on the lower-back rim of the shaved side oval where the jaw ramus drops.
    fn jaw_ramus_top(&self, side: f64) -> Vec3 {
        Vec3::new(
            side * self.slice_x,
            -self.side_r * 0.90,
            -self.side_r * 0.435,
        )
    }
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0x4EAD_0002);
    let (max_yaw, max_pitch, max_roll) = match settings.tilt {
        TiltRange::Gentle => (0.58, 0.34, 0.18),
        TiltRange::Dynamic => (1.15, 0.62, 0.38),
    };
    let yaw = rng.range(-max_yaw, max_yaw);
    let pitch = rng.range(-max_pitch, max_pitch);
    let roll = rng.range(-max_roll, max_roll);
    let rot = Mat3::from_euler(yaw, pitch, roll);

    // Classic Loomis equal thirds derived directly from the shaved side-plane radius:
    // slice_x = sqrt(R^2 - side_r^2) so the side oval lies EXACTLY on the sphere.
    let (radius, third, jaw_width) = match settings.style {
        HeadStyle::Standard => (0.80, 0.80 * SIDE_OVAL_RATIO, 0.50),
        HeadStyle::Stylized => (0.82, 0.82 * 0.56, 0.42),
        HeadStyle::Varied => {
            let r = rng.range(0.74, 0.86);
            (r, r * rng.range(0.54, 0.68), rng.range(0.40, 0.54))
        }
    };
    let slice_x = (radius * radius - third * third).max(0.0).sqrt();
    let hairline_y = third;
    let brow_y = 0.0;
    let nose_y = -third;
    let jaw_drop = third * 2.0;
    let eye_y = -third * 0.25;
    let mouth_y = -third * 1.33;

    Instance {
        camera: Camera::new(5.4, 0.52),
        rot,
        radius,
        side_r: third,
        slice_x,
        jaw_drop,
        jaw_width,
        hairline_y,
        brow_y,
        eye_y,
        nose_y,
        mouth_y,
    }
}

fn head_point(inst: &Instance, local: Vec3) -> Vec3 {
    inst.rot.mul_vec(local) + HEAD_OFFSET
}

fn is_front(inst: &Instance, local_normal: Vec3) -> bool {
    inst.rot.mul_vec(local_normal).normalized().z > -0.02
}

fn project_head(inst: &Instance, local: Vec3, ctx: PaintCtx, scale: f64) -> Option<Point> {
    inst.camera
        .project(head_point(inst, local), ctx.rect, scale)
}

/// Exact perspective silhouette circle of the cranium sphere as seen from the camera eye.
/// No rotated sphere point (such as the crown under forward pitch) can poke outside it.
fn sphere_silhouette(inst: &Instance, rect: Rect, scale: f64, samples: usize) -> Vec<Point> {
    let eye = inst.camera.eye_world();
    let to_eye = eye - HEAD_OFFSET;
    let d = to_eye.len();
    let r = inst.radius;
    if d <= r + 1e-4 {
        return Vec::new();
    }
    let u = to_eye * (1.0 / d);
    let sil_center = HEAD_OFFSET + u * (r * r / d);
    let sil_r = r * (1.0 - (r * r) / (d * d)).max(0.0).sqrt();
    let ref_up = if u.dot(Vec3::Y).abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let b1 = ref_up.cross(u).normalized();
    let b2 = u.cross(b1);

    let mut pts = Vec::with_capacity(samples);
    for i in 0..samples {
        let a = (i as f64 / samples as f64) * TAU;
        let world = sil_center + (b1 * a.cos() + b2 * a.sin()) * sil_r;
        if let Some(pt) = inst.camera.project(world, rect, scale) {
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
    draw_head(p, ctx, inst, settings, HEAD_SCALE, alpha, true, false);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    let prompt = Settings {
        step: LoomisStep::Sphere,
        show_neck: false,
        ..Settings::default()
    };
    draw_head(p, ctx, inst, prompt, HEAD_SCALE, 0.58, false, false);
    if let Some(crown) = project_head(inst, Vec3::new(0.0, inst.radius, 0.0), ctx, HEAD_SCALE) {
        p.fill(
            Circle::new(crown, ctx.stroke_width * 2.1),
            ctx.colors.accent.with_alpha(0.75),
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
    draw_head(
        p,
        ctx,
        inst,
        settings,
        HEAD_SCALE,
        opts.opacity,
        false,
        true,
    );
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(0x004A_91E2, Settings::default());
    draw_head(p, ctx, &inst, Settings::default(), 0.84, 0.94, true, false);
}

/// Stroke a cranium latitude arc (`hairline` or `brow`) lying directly on the sphere,
/// clipped strictly between the two shaved side planes (`|x| <= slice_x`).
fn draw_cranium_arc<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    y: f64,
    scale: f64,
    stroke: &xilem::kurbo::Stroke,
    color: Color,
) {
    let ring_r = (inst.radius * inst.radius - y * y).max(0.0).sqrt();
    if ring_r < 1e-4 {
        return;
    }
    let max_theta = (inst.slice_x / ring_r).clamp(0.0, 1.0).asin();
    let mut pts = Vec::with_capacity(29);
    for i in 0..=28 {
        let theta = -max_theta + (i as f64 / 28.0) * (2.0 * max_theta);
        let local = Vec3::new(theta.sin() * ring_r, y, theta.cos() * ring_r);
        if is_front(inst, local)
            && let Some(pt) = project_head(inst, local, ctx, scale)
        {
            pts.push(pt);
        }
    }
    if pts.len() >= 2 {
        p.stroke(open_poly(&pts), stroke, color).draw();
    }
}

/// Stroke a lower-face guide (`eye`, `nose`, `mouth`) spanning smoothly from the
/// left face border through the front centerline to the right face border.
fn draw_face_arc<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    y: f64,
    scale: f64,
    stroke: &xilem::kurbo::Stroke,
    color: Color,
) {
    let left = inst.face_edge(-1.0, y);
    let mid = inst.face_center(y);
    let right = inst.face_edge(1.0, y);
    let mut pts = Vec::with_capacity(25);
    for i in 0..=24 {
        let u = (i as f64 / 24.0) * 2.0 - 1.0; // -1 .. +1
        let edge = if u < 0.0 { left } else { right };
        let w = u.abs();
        // Smooth circular arch bowing forward to `mid` and landing cleanly on both edges.
        let arch = (1.0 - w * w).max(0.0).sqrt();
        let x = edge.x * w;
        let z = edge.z + (mid.z - edge.z) * arch;
        let local = Vec3::new(x, y, z);
        if let Some(pt) = project_head(inst, local, ctx, scale) {
            pts.push(pt);
        }
    }
    if pts.len() >= 2 {
        p.stroke(open_poly(&pts), stroke, color).draw();
    }
}

struct Palette {
    ink: Color,
    axis: Color,
    slice: Color,
    slice_fill: Color,
    jaw: Color,
    coral: Color,
    subtle: Color,
}

impl Palette {
    fn new(ctx: PaintCtx, alpha: f32, fill_base: bool, accent_all: bool) -> Self {
        let ink = ctx.ink().with_alpha(alpha);
        Self {
            ink,
            axis: if accent_all {
                ctx.guide_accent(alpha)
            } else {
                AXIS_AMBER.with_alpha(alpha * 0.96)
            },
            slice: if accent_all {
                ctx.guide_accent(alpha * 0.85)
            } else {
                SLICE_CYAN.with_alpha(alpha * 0.92)
            },
            slice_fill: SLICE_CYAN.with_alpha(alpha * 0.09),
            jaw: if fill_base {
                ink.with_alpha(alpha * 0.94)
            } else {
                JAW_CORAL.with_alpha(alpha * 0.90)
            },
            coral: JAW_CORAL.with_alpha(alpha * 0.86),
            subtle: if accent_all {
                ctx.guide_accent(alpha * 0.56)
            } else {
                ctx.ink().with_alpha(alpha * 0.40)
            },
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_head<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    scale: f64,
    alpha: f32,
    fill_base: bool,
    accent_all: bool,
) {
    let lw = ctx.stroke_width * 1.25;
    let pal = Palette::new(ctx, alpha, fill_base, accent_all);
    let side_sign = inst.visible_side();

    // 1. Optional neck cylinder + subtle shoulder tilt line below the skull.
    if settings.show_neck && settings.step >= LoomisStep::Jaw {
        let neck_top = Vec3::new(0.0, -inst.side_r * 0.90, -inst.radius * 0.28);
        let neck_bot = neck_top + Vec3::new(0.0, -0.58, -0.05);
        let neck_r = inst.radius * 0.34;
        let neck_col = pal.ink.with_alpha(alpha * 0.38);
        if let (Some(tl), Some(tr), Some(bl), Some(br)) = (
            project_head(inst, neck_top + Vec3::new(-neck_r, 0.0, 0.0), ctx, scale),
            project_head(inst, neck_top + Vec3::new(neck_r, 0.0, 0.0), ctx, scale),
            project_head(
                inst,
                neck_bot + Vec3::new(-neck_r * 1.12, 0.0, 0.0),
                ctx,
                scale,
            ),
            project_head(
                inst,
                neck_bot + Vec3::new(neck_r * 1.12, 0.0, 0.0),
                ctx,
                scale,
            ),
        ) {
            p.stroke(Line::new(tl, bl), &round_stroke(lw * 0.8), neck_col)
                .draw();
            p.stroke(Line::new(tr, br), &round_stroke(lw * 0.8), neck_col)
                .draw();
        }
        if let (Some(sl), Some(sr)) = (
            project_head(
                inst,
                neck_bot + Vec3::new(-inst.radius * 1.22, -0.05, 0.0),
                ctx,
                scale,
            ),
            project_head(
                inst,
                neck_bot + Vec3::new(inst.radius * 1.22, -0.05, 0.0),
                ctx,
                scale,
            ),
        ) {
            p.stroke(
                Line::new(sl, sr),
                &dashed_stroke(lw * 0.72, lw * 2.6, lw * 2.1),
                neck_col,
            )
            .draw();
        }
    }

    // 2. Exact perspective sphere silhouette + unified jaw fill (no horizontal seam).
    let sphere_pts = sphere_silhouette(inst, ctx.rect, scale, 64);
    let jaw_fill_pts = if settings.step >= LoomisStep::Jaw {
        let far = -side_sign;
        let chain = [
            inst.jaw_ramus_top(side_sign),
            inst.jaw_gonion(side_sign),
            inst.chin_corner(side_sign),
            inst.chin_corner(far),
            inst.jaw_gonion(far),
            inst.face_edge(far, inst.nose_y),
            inst.face_edge(far, inst.brow_y),
            inst.face_edge(side_sign, inst.brow_y),
        ];
        chain
            .into_iter()
            .filter_map(|v| project_head(inst, v, ctx, scale))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if fill_base && sphere_pts.len() >= 3 {
        let shade = ctx.shade_fill(0.76, alpha * 0.68);
        // Combine sphere and jaw into one convex silhouette fill so the neck stays
        // tucked behind the chin with zero internal seam or double-alpha overlap.
        let mut union = sphere_pts.clone();
        union.extend_from_slice(&jaw_fill_pts);
        let hull = convex_hull_2d(&union);
        if hull.len() >= 3 {
            p.fill(closed_poly(&hull), shade).draw();
        }
    }
    if sphere_pts.len() >= 3 {
        p.stroke(closed_poly(&sphere_pts), &round_stroke(lw * 1.18), pal.ink)
            .draw();
    }

    if settings.step == LoomisStep::Sphere {
        if let Some(crown) = project_head(inst, Vec3::new(0.0, inst.radius, 0.0), ctx, scale) {
            p.fill(Circle::new(crown, lw * 2.2), pal.axis).draw();
        }
        return;
    }

    // 3. Shaved side-plane oval lying EXACTLY on the sphere + temporal cross + ear (Step 2+).
    let slice_x = side_sign * inst.slice_x;
    let side_r = inst.side_r;
    let mut oval = Vec::with_capacity(40);
    for i in 0..40 {
        let a = (i as f64 / 40.0) * TAU;
        let local = Vec3::new(slice_x, a.sin() * side_r, a.cos() * side_r);
        if let Some(pt) = project_head(inst, local, ctx, scale) {
            oval.push(pt);
        }
    }
    if oval.len() >= 3 {
        if fill_base {
            p.fill(closed_poly(&oval), pal.slice_fill).draw();
        }
        p.stroke(closed_poly(&oval), &round_stroke(lw * 0.98), pal.slice)
            .draw();
        if let (Some(t), Some(b), Some(f), Some(bk)) = (
            project_head(inst, Vec3::new(slice_x, side_r, 0.0), ctx, scale),
            project_head(inst, Vec3::new(slice_x, -side_r, 0.0), ctx, scale),
            project_head(inst, Vec3::new(slice_x, 0.0, side_r), ctx, scale),
            project_head(inst, Vec3::new(slice_x, 0.0, -side_r), ctx, scale),
        ) {
            p.stroke(Line::new(t, b), &round_stroke(lw * 0.72), pal.slice)
                .draw();
            p.stroke(Line::new(f, bk), &round_stroke(lw * 0.72), pal.slice)
                .draw();
        }
        // Ear tucked strictly inside lower-back quadrant (brow -> nose height).
        let mut ear = Vec::with_capacity(20);
        for i in 0..20 {
            let a = (i as f64 / 20.0) * TAU;
            let local = Vec3::new(
                slice_x + side_sign * 0.012,
                -side_r * 0.49 + a.sin() * side_r * 0.45,
                -side_r * 0.30 + a.cos() * side_r * 0.21,
            );
            if let Some(pt) = project_head(inst, local, ctx, scale) {
                ear.push(pt);
            }
        }
        if ear.len() >= 3 {
            p.stroke(closed_poly(&ear), &round_stroke(lw * 0.8), pal.coral)
                .draw();
        }
    }

    if settings.step < LoomisStep::Brow {
        return;
    }

    // 4. Primary vertical centerline: smooth sphere arc (crown -> brow), then
    //    straight down the front facial plane (brow -> nose -> chin at Jaw+).
    let mut center_pts = Vec::with_capacity(30);
    for i in 0..=20 {
        let phi = FRAC_PI_2 - (i as f64 / 20.0) * FRAC_PI_2;
        let local = Vec3::new(0.0, phi.sin() * inst.radius, phi.cos() * inst.radius);
        if is_front(inst, local)
            && let Some(pt) = project_head(inst, local, ctx, scale)
        {
            center_pts.push(pt);
        }
    }
    if settings.step >= LoomisStep::Jaw {
        for y in [inst.nose_y, -inst.jaw_drop] {
            if let Some(pt) = project_head(inst, inst.face_center(y), ctx, scale) {
                center_pts.push(pt);
            }
        }
    }
    if center_pts.len() >= 2 {
        p.stroke(open_poly(&center_pts), &round_stroke(lw * 1.15), pal.axis)
            .draw();
    }

    // Brow equator (primary horizontal axis) and hairline (top third), both exact on the sphere.
    draw_cranium_arc(
        p,
        ctx,
        inst,
        inst.brow_y,
        scale,
        &round_stroke(lw * 1.15),
        pal.axis,
    );
    draw_cranium_arc(
        p,
        ctx,
        inst,
        inst.hairline_y,
        scale,
        &dashed_stroke(lw * 0.68, lw * 2.3, lw * 2.0),
        pal.subtle,
    );

    if settings.step < LoomisStep::Jaw {
        return;
    }

    // 5. Classic Loomis jaw silhouette (soft beveled chin, no double-V wireframe).
    let far = -side_sign;
    let jaw_chain = [
        inst.jaw_ramus_top(side_sign),
        inst.jaw_gonion(side_sign),
        inst.chin_corner(side_sign),
        inst.chin_corner(far),
        inst.jaw_gonion(far),
        inst.face_edge(far, inst.nose_y),
    ];
    let mut jaw_pts = Vec::with_capacity(jaw_chain.len());
    for pt3 in jaw_chain {
        if let Some(pt) = project_head(inst, pt3, ctx, scale) {
            jaw_pts.push(pt);
        }
    }
    if jaw_pts.len() >= 2 {
        p.stroke(open_poly(&jaw_pts), &round_stroke(lw * 1.15), pal.jaw)
            .draw();
    }

    // Subtle near-side cheek corner line turning from the shaved side plane into the face mask.
    let cheek_chain = [
        inst.face_edge(side_sign, inst.brow_y),
        inst.face_edge(side_sign, inst.nose_y),
        inst.chin_corner(side_sign),
    ];
    let mut cheek_pts = Vec::with_capacity(3);
    for pt3 in cheek_chain {
        if let Some(pt) = project_head(inst, pt3, ctx, scale) {
            cheek_pts.push(pt);
        }
    }
    if cheek_pts.len() >= 2 {
        p.stroke(
            open_poly(&cheek_pts),
            &round_stroke(lw * 0.80),
            pal.jaw.with_alpha(alpha * 0.42),
        )
        .draw();
    }

    // Nose-base line (bottom of middle third), landing cleanly on both face borders.
    draw_face_arc(
        p,
        ctx,
        inst,
        inst.nose_y,
        scale,
        &round_stroke(lw * 0.90),
        pal.axis.with_alpha(alpha * 0.86),
    );

    if settings.step < LoomisStep::Full {
        return;
    }

    // 6. Subtle eye & mouth placement guides (Step 5), touching both face edges cleanly.
    draw_face_arc(
        p,
        ctx,
        inst,
        inst.eye_y,
        scale,
        &dashed_stroke(lw * 0.68, lw * 2.1, lw * 2.0),
        pal.subtle,
    );
    draw_face_arc(
        p,
        ctx,
        inst,
        inst.mouth_y,
        scale,
        &dashed_stroke(lw * 0.68, lw * 2.1, lw * 2.0),
        pal.subtle,
    );

    if settings.detail == HeadDetail::Planes {
        let brow_l = Vec3::new(-inst.slice_x * 0.62, inst.brow_y, inst.radius * 0.80);
        let brow_r = Vec3::new(inst.slice_x * 0.62, inst.brow_y, inst.radius * 0.80);
        let cheek_l = inst.face_edge(-1.0, inst.nose_y);
        let cheek_r = inst.face_edge(1.0, inst.nose_y);
        let nose_top = inst.face_center(inst.brow_y);
        let nose_tip = Vec3::new(0.0, inst.nose_y + 0.03, inst.radius * 1.04);
        let nose_bot = inst.face_center(inst.nose_y);
        for (a, b) in [
            (brow_l, cheek_l),
            (brow_r, cheek_r),
            (nose_top, nose_tip),
            (nose_tip, nose_bot),
        ] {
            if let (Some(pa), Some(pb)) = (
                project_head(inst, a, ctx, scale),
                project_head(inst, b, ctx, scale),
            ) {
                p.stroke(Line::new(pa, pb), &round_stroke(lw * 0.82), pal.coral)
                    .draw();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_landmarks_vertical_order_and_sphere_fit() {
        let rect = Rect::new(0.0, 0.0, 800.0, 600.0);
        for style in [HeadStyle::Standard, HeadStyle::Stylized, HeadStyle::Varied] {
            for seed in 0..100 {
                let inst = generate(
                    seed,
                    Settings {
                        style,
                        tilt: TiltRange::Dynamic,
                        detail: HeadDetail::Planes,
                        ..Settings::default()
                    },
                );
                assert!(inst.hairline_y > inst.brow_y);
                assert!(inst.brow_y > inst.eye_y);
                assert!(inst.eye_y > inst.nose_y);
                assert!(inst.nose_y > inst.mouth_y);
                assert!(inst.mouth_y > -inst.jaw_drop);

                // Pythagorean check: every point on the side oval sits exactly on the sphere.
                let dist_sq = inst.slice_x * inst.slice_x + inst.side_r * inst.side_r;
                assert!((dist_sq - inst.radius * inst.radius).abs() < 1e-9);

                // Exact tangent-cone check: rotated crown lies on or inside the perspective silhouette.
                let eye = inst.camera.eye_world();
                let to_center = HEAD_OFFSET - eye;
                let d = to_center.len();
                let axis = to_center * (1.0 / d);
                let sin_half = (inst.radius / d).clamp(0.0, 1.0);
                let cos_half = (1.0 - sin_half * sin_half).sqrt();
                let crown_w = head_point(&inst, Vec3::new(0.0, inst.radius, 0.0));
                let crown_dir = (crown_w - eye).normalized();
                assert!(crown_dir.dot(axis) >= cos_half - 1e-6);

                let sil = sphere_silhouette(&inst, rect, HEAD_SCALE, 64);
                assert_eq!(sil.len(), 64);

                let chin = inst
                    .camera
                    .project(head_point(&inst, inst.chin_corner(1.0)), rect, HEAD_SCALE)
                    .unwrap();
                assert!(chin.x.is_finite() && chin.y.is_finite());
            }
        }
    }
}
