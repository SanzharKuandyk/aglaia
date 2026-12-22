//! Gesture Armature Sprints: timed contrapposto poses with line of action,
//! tilted ribcage/pelvis masses, limb proportions and plumb balance line.

use xilem::{
    kurbo::{Circle, Line, Point},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{
        BOX_EDGES, BOX_FACES, BoxGeom, Camera, Mat3, Vec3, closed_poly, dashed_stroke, open_poly,
        round_stroke,
    },
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

const GROUND_Y: f64 = -1.25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GestureStyle {
    StickFlow,
    #[default]
    Masses,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PoseEnergy {
    #[default]
    Standing,
    Dynamic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub style: GestureStyle,
    pub energy: PoseEnergy,
    pub show_balance: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            style: GestureStyle::Masses,
            energy: PoseEnergy::Standing,
            show_balance: true,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub camera: Camera,
    pub pelvis: Vec3,
    pub ribcage: Vec3,
    pub neck: Vec3,
    pub head: Vec3,
    pub head_r: f64,
    pub sh_l: Vec3,
    pub sh_r: Vec3,
    pub hip_l: Vec3,
    pub hip_r: Vec3,
    pub elbow_l: Vec3,
    pub hand_l: Vec3,
    pub elbow_r: Vec3,
    pub hand_r: Vec3,
    pub knee_l: Vec3,
    pub foot_l: Vec3,
    pub knee_r: Vec3,
    pub foot_r: Vec3,
    pub pelvis_box: BoxGeom,
    pub rib_box: BoxGeom,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0x6E57_0009);
    let camera = Camera::new(6.2, 0.50).with_pitch(rng.range(-0.10, 0.16));

    let facing = rng.range(-0.95, 0.95);
    let lean = match settings.energy {
        PoseEnergy::Standing => rng.range(-0.22, 0.22),
        PoseEnergy::Dynamic => rng.range(-0.48, 0.48),
    };
    let pelvis_tilt = match settings.energy {
        PoseEnergy::Standing => rng.range(-0.26, 0.26),
        PoseEnergy::Dynamic => rng.range(-0.38, 0.38),
    };
    // Contrapposto: ribcage tilts opposite to pelvis.
    let rib_tilt = -pelvis_tilt * rng.range(0.65, 1.15);
    let twist = rng.range(-0.35, 0.35);

    let pelvis = Vec3::new(lean * 0.35, -0.05, 0.0);
    let spine_bend = Vec3::new(lean * 0.45, 0.62, rng.range(-0.16, 0.16));
    let ribcage = pelvis + spine_bend;
    let neck = ribcage + Vec3::new(lean * 0.18, 0.34, 0.02);
    let head = neck + Vec3::new(rng.range(-0.08, 0.08), 0.24, rng.range(-0.06, 0.10));
    let head_r = 0.20;

    let pel_rot = Mat3::from_euler(facing - twist * 0.4, rng.range(-0.12, 0.12), pelvis_tilt);
    let rib_rot = Mat3::from_euler(facing + twist * 0.6, rng.range(-0.16, 0.18), rib_tilt);

    let sh_l = ribcage + rib_rot.mul_vec(Vec3::new(-0.34, 0.22, 0.0));
    let sh_r = ribcage + rib_rot.mul_vec(Vec3::new(0.34, 0.22, 0.0));
    let hip_l = pelvis + pel_rot.mul_vec(Vec3::new(-0.20, -0.08, 0.0));
    let hip_r = pelvis + pel_rot.mul_vec(Vec3::new(0.20, -0.08, 0.0));

    // Arms: constrained natural poses (hips, raised, reaching, relaxed).
    let (elbow_l, hand_l) = make_arm(&mut rng, sh_l, -1.0, settings.energy);
    let (elbow_r, hand_r) = make_arm(&mut rng, sh_r, 1.0, settings.energy);

    // Legs: weight leg grounded directly under center of mass; free leg steps/bends.
    let weight_left = pelvis_tilt >= 0.0;
    let (knee_l, foot_l) = make_leg(&mut rng, hip_l, -1.0, weight_left, settings.energy);
    let (knee_r, foot_r) = make_leg(&mut rng, hip_r, 1.0, !weight_left, settings.energy);

    let pelvis_box = BoxGeom::new(Vec3::new(0.24, 0.15, 0.16), pel_rot, pelvis);
    let rib_box = BoxGeom::new(Vec3::new(0.28, 0.26, 0.19), rib_rot, ribcage);

    Instance {
        camera,
        pelvis,
        ribcage,
        neck,
        head,
        head_r,
        sh_l,
        sh_r,
        hip_l,
        hip_r,
        elbow_l,
        hand_l,
        elbow_r,
        hand_r,
        knee_l,
        foot_l,
        knee_r,
        foot_r,
        pelvis_box,
        rib_box,
    }
}

fn make_arm(rng: &mut Rng, shoulder: Vec3, side: f64, energy: PoseEnergy) -> (Vec3, Vec3) {
    let lift = match energy {
        PoseEnergy::Standing => rng.range(-0.95, 0.35),
        PoseEnergy::Dynamic => rng.range(-0.85, 0.95),
    };
    let out = rng.range(0.18, 0.72) * side;
    let fwd = rng.range(-0.35, 0.45);
    let upper_dir = Vec3::new(out, lift, fwd).normalized();
    let elbow = shoulder + upper_dir * 0.46;

    let fore_dir = Vec3::new(
        rng.range(-0.35, 0.55) * side,
        rng.range(-0.85, 0.75),
        rng.range(-0.25, 0.65),
    )
    .normalized();
    let hand = elbow + fore_dir * 0.44;
    (elbow, hand)
}

fn make_leg(
    rng: &mut Rng,
    hip: Vec3,
    side: f64,
    weight_bearing: bool,
    energy: PoseEnergy,
) -> (Vec3, Vec3) {
    if weight_bearing && energy == PoseEnergy::Standing {
        let foot = Vec3::new(hip.x * 0.45, GROUND_Y, rng.range(-0.08, 0.08));
        let mid = hip.lerp(foot, 0.5) + Vec3::new(0.0, 0.02, 0.08);
        return (mid, foot);
    }
    let spread = match energy {
        PoseEnergy::Standing => rng.range(0.16, 0.44) * side,
        PoseEnergy::Dynamic => rng.range(0.28, 0.76) * side,
    };
    let step_z = rng.range(-0.32, 0.42);
    let foot_y = if energy == PoseEnergy::Dynamic && !weight_bearing && rng.chance(0.35) {
        GROUND_Y + rng.range(0.14, 0.42)
    } else {
        GROUND_Y
    };
    let foot = Vec3::new(hip.x + spread, foot_y, step_z);
    let knee_bend = Vec3::new(spread * 0.25, 0.06, rng.range(0.12, 0.34));
    let knee = hip.lerp(foot, 0.48) + knee_bend;
    (knee, foot)
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    alpha: f32,
) {
    draw_figure(p, ctx, inst, settings, alpha, false);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    // Only the sweeping line of action + ground dot so artist builds the pose around it.
    let scale = 0.82;
    let lw = ctx.stroke_width * 1.4;
    let spine: Vec<Point> = [
        inst.foot_l.lerp(inst.foot_r, 0.5),
        inst.pelvis,
        inst.ribcage,
        inst.head,
    ]
    .into_iter()
    .filter_map(|v| inst.camera.project(v, ctx.rect, scale))
    .collect();
    if spine.len() >= 2 {
        p.stroke(
            open_poly(&spine),
            &round_stroke(lw * 1.2),
            ctx.colors.accent.with_alpha(0.78),
        )
        .draw();
        p.fill(
            Circle::new(spine[0], lw * 2.4),
            ctx.colors.accent.with_alpha(0.78),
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
    draw_figure(p, ctx, inst, settings, opts.opacity, true);
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(0x6E11_0421, Settings::default());
    draw_figure(p, ctx, &inst, Settings::default(), 0.94, false);
}

fn draw_figure<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    alpha: f32,
    accent_wire: bool,
) {
    let scale = 0.82;
    let lw = ctx.stroke_width * 1.3;
    let ink = if accent_wire {
        ctx.guide_accent(alpha)
    } else {
        ctx.ink().with_alpha(alpha)
    };
    let accent = ctx.guide_accent(alpha * 0.85);
    let proj = |v: Vec3| inst.camera.project(v, ctx.rect, scale);

    // Ground line beneath feet.
    if let (Some(g0), Some(g1)) = (
        proj(Vec3::new(-0.9, GROUND_Y, 0.0)),
        proj(Vec3::new(0.9, GROUND_Y, 0.0)),
    ) {
        p.stroke(
            Line::new(g0, g1),
            &round_stroke(lw * 0.8),
            ink.with_alpha(alpha * 0.35),
        )
        .draw();
    }

    // Balance plumb line from pit of neck down to ground.
    if settings.show_balance
        && let (Some(top), Some(bot)) = (
            proj(inst.neck),
            proj(Vec3::new(inst.neck.x, GROUND_Y, inst.neck.z)),
        )
    {
        p.stroke(
            Line::new(top, bot),
            &dashed_stroke(lw * 0.8, lw * 2.8, lw * 2.4),
            accent.with_alpha(alpha * 0.52),
        )
        .draw();
    }

    // Torso masses if enabled.
    if settings.style == GestureStyle::Masses {
        for bx in [inst.pelvis_box, inst.rib_box] {
            draw_mass_box(p, ctx, bx, inst.camera, scale, lw, alpha, ink, !accent_wire);
        }
    }

    // Line of action + tilt bars (shoulders & hips).
    let spine_pts: Vec<Point> = [inst.pelvis, inst.ribcage, inst.neck, inst.head]
        .into_iter()
        .filter_map(proj)
        .collect();
    if spine_pts.len() >= 2 {
        p.stroke(open_poly(&spine_pts), &round_stroke(lw * 1.25), accent)
            .draw();
    }
    for (a, b) in [(inst.sh_l, inst.sh_r), (inst.hip_l, inst.hip_r)] {
        if let (Some(pa), Some(pb)) = (proj(a), proj(b)) {
            p.stroke(Line::new(pa, pb), &round_stroke(lw * 1.2), accent)
                .draw();
        }
    }

    // Limbs.
    let limbs = [
        (inst.sh_l, inst.elbow_l, inst.hand_l),
        (inst.sh_r, inst.elbow_r, inst.hand_r),
        (inst.hip_l, inst.knee_l, inst.foot_l),
        (inst.hip_r, inst.knee_r, inst.foot_r),
    ];
    for (a, b, c) in limbs {
        if let (Some(pa), Some(pb), Some(pc)) = (proj(a), proj(b), proj(c)) {
            p.stroke(Line::new(pa, pb), &round_stroke(lw * 1.25), ink)
                .draw();
            p.stroke(Line::new(pb, pc), &round_stroke(lw * 1.05), ink)
                .draw();
            p.fill(Circle::new(pb, lw * 1.6), ink).draw();
            p.fill(Circle::new(pc, lw * 1.5), accent).draw();
        }
    }

    // Head circle.
    if let (Some(hc), Some(he)) = (proj(inst.head), proj(inst.head + Vec3::X * inst.head_r)) {
        let r = (he.x - hc.x).abs().max(4.0);
        if !accent_wire {
            p.fill(Circle::new(hc, r), ctx.shade_fill(0.68, alpha * 0.85))
                .draw();
        }
        p.stroke(Circle::new(hc, r), &round_stroke(lw * 1.2), ink)
            .draw();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_mass_box<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    bx: BoxGeom,
    cam: Camera,
    scale: f64,
    lw: f64,
    alpha: f32,
    ink: xilem::Color,
    shaded: bool,
) {
    let eye = cam.eye_world();
    let light = Vec3::new(-0.4, 0.7, 0.55).normalized();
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
            let ndl = (bx.face_normal(f).dot(light) * 0.5 + 0.5).clamp(0.0, 1.0);
            let quad = [
                pts[BOX_FACES[f][0]],
                pts[BOX_FACES[f][1]],
                pts[BOX_FACES[f][2]],
                pts[BOX_FACES[f][3]],
            ];
            p.fill(closed_poly(&quad), ctx.shade_fill(ndl, alpha * 0.78))
                .draw();
        }
    }
    for (e_idx, &(a, b)) in BOX_EDGES.iter().enumerate() {
        let (f0, f1) = crate::app::training::math3d::BOX_EDGE_FACES[e_idx];
        if vis[f0] || vis[f1] {
            p.stroke(Line::new(pts[a], pts[b]), &round_stroke(lw * 0.85), ink)
                .draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_gesture_keeps_a_grounded_foot() {
        for seed in 0..100 {
            let inst = generate(
                seed,
                Settings {
                    style: GestureStyle::Masses,
                    energy: PoseEnergy::Standing,
                    show_balance: true,
                },
            );
            assert!(
                (inst.foot_l.y - GROUND_Y).abs() < 1e-6 || (inst.foot_r.y - GROUND_Y).abs() < 1e-6
            );
        }
    }
}
