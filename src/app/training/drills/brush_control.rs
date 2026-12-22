//! Brush & Taper Control: analytical width/pressure ribbons for entry-exit
//! tapers, eyelash/hair flicks, line-weight pulses and opacity ramps.

use std::f64::consts::PI;

use xilem::{
    kurbo::{Circle, Point, Rect, Vec2},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{closed_poly, dashed_stroke, open_poly, round_stroke},
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RibbonProfile {
    #[default]
    EntryExitTaper,
    FlickTaper,
    WeightPulse,
    ValueRamp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum StrokeLength {
    Short,
    #[default]
    Long,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub profile: RibbonProfile,
    pub length: StrokeLength,
}

#[derive(Clone, Debug)]
pub(crate) struct Ribbon {
    /// Centerline points in normalized `[0, 1] x [0, 1]` coordinates.
    pub spine: Vec<(f64, f64)>,
    /// Target half-width in normalized fraction of min(width, height).
    pub half_widths: Vec<f64>,
    /// Target opacity in `[0.12, 1.0]` for `ValueRamp`.
    pub opacities: Vec<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub profile: RibbonProfile,
    pub ribbons: Vec<Ribbon>,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0xB805_0010);
    let count = match settings.length {
        StrokeLength::Short => 4,
        StrokeLength::Long => 3,
    };
    let span = match settings.length {
        StrokeLength::Short => 0.44,
        StrokeLength::Long => 0.76,
    };

    let mut ribbons = Vec::with_capacity(count);
    for i in 0..count {
        let base_y = 0.20 + (i as f64 / (count.max(2) - 1) as f64) * 0.60;
        let x0 = (0.5 - span * 0.5 + rng.range(-0.04, 0.04)).clamp(0.08, 0.40);
        let x1 = (x0 + span).clamp(0.55, 0.92);
        let y0 = (base_y + rng.range(-0.05, 0.05)).clamp(0.14, 0.86);
        let y1 = (base_y + rng.range(-0.05, 0.05)).clamp(0.14, 0.86);
        let bow = rng.range(-0.10, 0.10);

        let steps = 28usize;
        let mut spine = Vec::with_capacity(steps);
        let mut half_widths = Vec::with_capacity(steps);
        let mut opacities = Vec::with_capacity(steps);
        let max_hw = rng.range(0.022, 0.036);
        for s in 0..steps {
            let t = s as f64 / (steps - 1) as f64;
            let x = x0 + (x1 - x0) * t;
            let y = (y0 + (y1 - y0) * t + (t * PI).sin() * bow).clamp(0.08, 0.92);
            spine.push((x, y));

            let (hw, op) = match settings.profile {
                RibbonProfile::EntryExitTaper => {
                    let env = (t * PI).sin().powf(0.85);
                    ((max_hw * env).max(0.0025), 1.0)
                }
                RibbonProfile::FlickTaper => {
                    let env = (1.0 - t).powf(1.35);
                    ((max_hw * env).max(0.0022), 1.0)
                }
                RibbonProfile::WeightPulse => {
                    let env = 0.25 + 0.75 * (t * PI * 3.0).sin().abs();
                    ((max_hw * env).max(0.003), 1.0)
                }
                RibbonProfile::ValueRamp => (max_hw * 0.82, 0.14 + 0.86 * t),
            };
            half_widths.push(hw);
            opacities.push(op);
        }
        ribbons.push(Ribbon {
            spine,
            half_widths,
            opacities,
        });
    }

    Instance {
        profile: settings.profile,
        ribbons,
    }
}

fn ribbon_outline(rect: Rect, ribbon: &Ribbon) -> (Vec<Point>, Vec<Point>, Vec<Point>) {
    let side = rect.width().min(rect.height());
    let pts: Vec<Point> = ribbon
        .spine
        .iter()
        .map(|&(nx, ny)| Point::new(rect.x0 + nx * rect.width(), rect.y0 + ny * rect.height()))
        .collect();
    let n = pts.len();
    let mut upper = Vec::with_capacity(n);
    let mut lower = Vec::with_capacity(n);
    for i in 0..n {
        let dir = if i == 0 {
            pts[1] - pts[0]
        } else if i + 1 == n {
            pts[n - 1] - pts[n - 2]
        } else {
            pts[i + 1] - pts[i - 1]
        };
        let len = dir.hypot().max(1e-3);
        let normal = Vec2::new(-dir.y / len, dir.x / len);
        let hw = (ribbon.half_widths[i] * side).max(1.2);
        upper.push(pts[i] + normal * hw);
        lower.push(pts[i] - normal * hw);
    }
    (pts, upper, lower)
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    alpha: f32,
) {
    draw_ribbons(p, ctx, inst, true, alpha, false);
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    // Soft translucent ribbon envelope so artist tries to fill/match width & taper in one pass.
    draw_ribbons(p, ctx, inst, true, 0.34, false);
}

pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    opts: CompareOptions,
) {
    draw_ribbons(p, ctx, inst, false, opts.opacity, true);
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(
        0xB800_1234,
        Settings {
            profile: RibbonProfile::EntryExitTaper,
            length: StrokeLength::Long,
        },
    );
    draw_ribbons(p, ctx, &inst, true, 0.94, false);
}

fn draw_ribbons<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    fill_body: bool,
    alpha: f32,
    accent_outline: bool,
) {
    let lw = ctx.stroke_width * 1.15;
    let ink = ctx.ink();
    let accent = ctx.colors.accent;

    for ribbon in &inst.ribbons {
        let (center, upper, lower) = ribbon_outline(ctx.rect, ribbon);
        if center.len() < 2 {
            continue;
        }
        if fill_body {
            if inst.profile == RibbonProfile::ValueRamp {
                for i in 0..center.len() - 1 {
                    let quad = [upper[i], upper[i + 1], lower[i + 1], lower[i]];
                    let op = (ribbon.opacities[i] as f32) * alpha;
                    p.fill(closed_poly(&quad), ink.with_alpha(op)).draw();
                }
            } else {
                let mut poly = upper.clone();
                poly.extend(lower.iter().rev().copied());
                p.fill(closed_poly(&poly), ink.with_alpha(alpha * 0.78))
                    .draw();
            }
        }
        let mut outline = upper;
        outline.extend(lower.iter().rev().copied());
        let edge_col = if accent_outline {
            ctx.guide_accent(alpha)
        } else {
            ctx.guide_accent(alpha * 0.72)
        };
        p.stroke(closed_poly(&outline), &round_stroke(lw), edge_col)
            .draw();
        p.stroke(
            open_poly(&center),
            &dashed_stroke(lw * 0.75, lw * 2.8, lw * 2.4),
            edge_col.with_alpha(alpha * 0.55),
        )
        .draw();
        p.fill(
            Circle::new(center[0], lw * 2.2),
            accent.with_alpha(alpha.max(0.75)),
        )
        .draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brush_ribbons_stay_positive_and_in_bounds() {
        for profile in [
            RibbonProfile::EntryExitTaper,
            RibbonProfile::FlickTaper,
            RibbonProfile::WeightPulse,
            RibbonProfile::ValueRamp,
        ] {
            for seed in 0..80 {
                let inst = generate(
                    seed,
                    Settings {
                        profile,
                        length: StrokeLength::Long,
                    },
                );
                assert!(!inst.ribbons.is_empty());
                for r in inst.ribbons {
                    assert!(r.half_widths.iter().all(|&w| w > 0.0));
                    assert!(
                        r.spine
                            .iter()
                            .all(|&(x, y)| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y))
                    );
                }
            }
        }
    }
}
