//! Ghosted Lines & Curves: single-stroke dot pairs, C/S curve arcs,
//! superimposed re-trace paths and parallel/converging plane grids.

use xilem::{
    kurbo::{BezPath, Circle, Line, Point, Rect},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{dashed_stroke, round_stroke},
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LinePattern {
    #[default]
    DotPairs,
    CurveArcs,
    Superimposed,
    ParallelPlanes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LineDensity {
    #[default]
    Light,
    Dense,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub pattern: LinePattern,
    pub density: LineDensity,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CurvePrompt {
    /// Normalized coordinates in `[0.08, 0.92]`.
    pub p0: (f64, f64),
    pub c1: (f64, f64),
    pub c2: (f64, f64),
    pub p3: (f64, f64),
    pub curved: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub pattern: LinePattern,
    pub prompts: Vec<CurvePrompt>,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0x11AE_0006);
    let count = match (settings.pattern, settings.density) {
        (LinePattern::Superimposed, LineDensity::Light) => 3,
        (LinePattern::Superimposed, LineDensity::Dense) => 5,
        (LinePattern::ParallelPlanes, LineDensity::Light) => 5,
        (LinePattern::ParallelPlanes, LineDensity::Dense) => 9,
        (_, LineDensity::Light) => 5,
        (_, LineDensity::Dense) => 9,
    };

    let mut prompts = Vec::with_capacity(count);
    match settings.pattern {
        LinePattern::DotPairs => {
            for _ in 0..count {
                let mut best = None;
                for _ in 0..16 {
                    let x0 = rng.range(0.10, 0.90);
                    let y0 = rng.range(0.12, 0.88);
                    let angle = rng.range(0.0, std::f64::consts::TAU);
                    let dist = rng.range(0.24, 0.62);
                    let x1 = (x0 + angle.cos() * dist).clamp(0.10, 0.90);
                    let y1 = (y0 + angle.sin() * dist).clamp(0.12, 0.88);
                    let d = (x1 - x0).hypot(y1 - y0);
                    if d >= 0.22 {
                        best = Some(CurvePrompt {
                            p0: (x0, y0),
                            c1: ((x0 * 2.0 + x1) / 3.0, (y0 * 2.0 + y1) / 3.0),
                            c2: ((x0 + x1 * 2.0) / 3.0, (y0 + y1 * 2.0) / 3.0),
                            p3: (x1, y1),
                            curved: false,
                        });
                        break;
                    }
                }
                if let Some(p) = best {
                    prompts.push(p);
                }
            }
        }
        LinePattern::CurveArcs | LinePattern::Superimposed => {
            for i in 0..count {
                let row_y = 0.16 + (i as f64 / (count.max(2) - 1) as f64) * 0.68;
                let left_x = rng.range(0.10, 0.22);
                let right_x = rng.range(0.78, 0.90);
                let y0 = (row_y + rng.range(-0.07, 0.07)).clamp(0.12, 0.88);
                let y3 = (row_y + rng.range(-0.07, 0.07)).clamp(0.12, 0.88);
                let s_curve = rng.chance(0.45);
                let amp1 = rng.range(0.08, 0.18) * rng.sign();
                let amp2 = if s_curve { -amp1 * 0.85 } else { amp1 };
                let c1 = (
                    left_x + (right_x - left_x) * 0.33,
                    (y0 + amp1).clamp(0.08, 0.92),
                );
                let c2 = (
                    left_x + (right_x - left_x) * 0.67,
                    (y3 + amp2).clamp(0.08, 0.92),
                );
                prompts.push(CurvePrompt {
                    p0: (left_x, y0),
                    c1,
                    c2,
                    p3: (right_x, y3),
                    curved: true,
                });
            }
        }
        LinePattern::ParallelPlanes => {
            let tilt = rng.range(-0.42, 0.42);
            let converge = rng.range(-0.14, 0.14);
            for i in 0..count {
                let t = i as f64 / (count.max(2) - 1) as f64;
                let y0 = 0.16 + t * 0.68;
                let y1 = (y0 + tilt * 0.35 + (t - 0.5) * converge).clamp(0.10, 0.90);
                let x0 = 0.12;
                let x1 = 0.88;
                prompts.push(CurvePrompt {
                    p0: (x0, y0),
                    c1: (x0 + 0.25, y0 + (y1 - y0) * 0.33),
                    c2: (x0 + 0.50, y0 + (y1 - y0) * 0.67),
                    p3: (x1, y1),
                    curved: false,
                });
            }
        }
    }

    Instance {
        pattern: settings.pattern,
        prompts,
    }
}

fn map_pt(rect: Rect, (nx, ny): (f64, f64)) -> Point {
    Point::new(rect.x0 + nx * rect.width(), rect.y0 + ny * rect.height())
}

fn bezier_for(rect: Rect, pr: CurvePrompt) -> BezPath {
    let mut path = BezPath::new();
    let p0 = map_pt(rect, pr.p0);
    let p3 = map_pt(rect, pr.p3);
    path.move_to(p0);
    if pr.curved {
        path.curve_to(map_pt(rect, pr.c1), map_pt(rect, pr.c2), p3);
    } else {
        path.line_to(p3);
    }
    path
}

fn curve_midpoint(rect: Rect, pr: CurvePrompt) -> Point {
    let p0 = map_pt(rect, pr.p0);
    let c1 = map_pt(rect, pr.c1);
    let c2 = map_pt(rect, pr.c2);
    let p3 = map_pt(rect, pr.p3);
    Point::new(
        0.125 * p0.x + 0.375 * c1.x + 0.375 * c2.x + 0.125 * p3.x,
        0.125 * p0.y + 0.375 * c1.y + 0.375 * c2.y + 0.125 * p3.y,
    )
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    alpha: f32,
) {
    let lw = ctx.stroke_width * 1.3;
    let ink = ctx.ink().with_alpha(alpha);
    let accent = ctx.colors.accent.with_alpha(alpha);
    for &pr in &inst.prompts {
        let path = bezier_for(ctx.rect, pr);
        p.stroke(&path, &round_stroke(lw), ink).draw();
        p.fill(Circle::new(map_pt(ctx.rect, pr.p0), lw * 2.0), accent)
            .draw();
        p.fill(Circle::new(map_pt(ctx.rect, pr.p3), lw * 2.0), accent)
            .draw();
    }
}

pub(crate) fn paint_solve_prompt<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
) {
    let lw = ctx.stroke_width * 1.3;
    let accent = ctx.colors.accent.with_alpha(0.88);
    let faint = ctx.ink().with_alpha(0.32);

    for (idx, &pr) in inst.prompts.iter().enumerate() {
        let p0 = map_pt(ctx.rect, pr.p0);
        let p3 = map_pt(ctx.rect, pr.p3);
        match inst.pattern {
            LinePattern::DotPairs => {
                p.fill(Circle::new(p0, lw * 2.6), accent).draw();
                p.fill(Circle::new(p3, lw * 2.6), accent).draw();
                // Tiny directional tick toward partner so pairs stay unambiguous.
                let dir = p3 - p0;
                let len = dir.hypot().max(1.0);
                let u = dir / len;
                p.stroke(
                    Line::new(p0, p0 + u * (lw * 8.0)),
                    &round_stroke(lw * 0.9),
                    faint,
                )
                .draw();
                p.stroke(
                    Line::new(p3, p3 - u * (lw * 8.0)),
                    &round_stroke(lw * 0.9),
                    faint,
                )
                .draw();
            }
            LinePattern::CurveArcs => {
                let mid = curve_midpoint(ctx.rect, pr);
                p.fill(Circle::new(p0, lw * 2.5), accent).draw();
                p.fill(Circle::new(p3, lw * 2.5), accent).draw();
                p.stroke(Circle::new(mid, lw * 3.0), &round_stroke(lw), accent)
                    .draw();
            }
            LinePattern::Superimposed => {
                let path = bezier_for(ctx.rect, pr);
                p.stroke(&path, &round_stroke(lw * 1.15), faint).draw();
                p.fill(Circle::new(p0, lw * 2.4), accent).draw();
                p.fill(Circle::new(p3, lw * 2.4), accent).draw();
            }
            LinePattern::ParallelPlanes => {
                if idx == 0 || idx + 1 == inst.prompts.len() {
                    let path = bezier_for(ctx.rect, pr);
                    p.stroke(&path, &round_stroke(lw * 1.1), faint).draw();
                }
                p.fill(Circle::new(p0, lw * 2.2), accent).draw();
                p.fill(Circle::new(p3, lw * 2.2), accent).draw();
            }
        }
    }
}

pub(crate) fn paint_solution<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    opts: CompareOptions,
) {
    let lw = ctx.stroke_width * 1.3;
    let col = ctx.guide_accent(opts.opacity);
    for &pr in &inst.prompts {
        let path = bezier_for(ctx.rect, pr);
        p.stroke(&path, &dashed_stroke(lw * 1.15, lw * 4.0, lw * 2.6), col)
            .draw();
    }
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(
        0x1199_4433,
        Settings {
            pattern: LinePattern::CurveArcs,
            density: LineDensity::Light,
        },
    );
    paint_reference(p, ctx, &inst, 0.92);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_stay_within_safe_margins() {
        for pattern in [
            LinePattern::DotPairs,
            LinePattern::CurveArcs,
            LinePattern::Superimposed,
            LinePattern::ParallelPlanes,
        ] {
            for seed in 0..100 {
                let inst = generate(
                    seed,
                    Settings {
                        pattern,
                        density: LineDensity::Dense,
                    },
                );
                assert!(!inst.prompts.is_empty());
                for pr in inst.prompts {
                    for (x, y) in [pr.p0, pr.c1, pr.c2, pr.p3] {
                        assert!((0.05..=0.95).contains(&x));
                        assert!((0.05..=0.95).contains(&y));
                    }
                }
            }
        }
    }
}
