//! Negative Space & Proportion Sighting: asymmetric angular cutouts, vessel
//! silhouettes and overlapping gap clusters for angle and ratio accuracy.

use std::f64::consts::TAU;

use xilem::{
    kurbo::{Line, Point, Rect},
    masonry::imaging::{PaintSink, Painter},
};

use crate::app::training::{
    math3d::{closed_poly, dashed_stroke, round_stroke},
    session::{CompareOptions, Rng},
};

use super::PaintCtx;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NegSubject {
    #[default]
    AngularCutouts,
    VesselProfile,
    GapCluster,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GridHint {
    #[default]
    Off,
    Halves,
    Thirds,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub subject: NegSubject,
    pub grid: GridHint,
    pub negative_only: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    /// Polygons in normalized `[0, 1] x [0, 1]` coordinates.
    pub polygons: Vec<Vec<(f64, f64)>>,
}

pub(crate) fn generate(seed: u64, settings: Settings) -> Instance {
    let mut rng = Rng::new(seed ^ 0xAE6A_0008);
    let polygons = match settings.subject {
        NegSubject::AngularCutouts => {
            // Star-ordered polar vertices guarantee a simple non-self-intersecting polygon.
            let n = 7 + rng.usize(5);
            let aspect_x = rng.range(0.75, 1.15);
            let aspect_y = rng.range(0.75, 1.15);
            let mut angles: Vec<f64> = (0..n)
                .map(|i| {
                    let base = (i as f64 / n as f64) * TAU;
                    base + rng.range(-0.18, 0.18)
                })
                .collect();
            angles.sort_by(|a, b| a.total_cmp(b));
            let poly: Vec<(f64, f64)> = angles
                .into_iter()
                .map(|a| {
                    let r = rng.range(0.16, 0.38);
                    (
                        (0.5 + a.cos() * r * aspect_x).clamp(0.08, 0.92),
                        (0.5 + a.sin() * r * aspect_y).clamp(0.08, 0.92),
                    )
                })
                .collect();
            vec![poly]
        }
        NegSubject::VesselProfile => {
            // Asymmetric silhouette profile (bust / vessel / collar angles).
            let levels = 6usize;
            let mut left = Vec::with_capacity(levels);
            let mut right = Vec::with_capacity(levels);
            let sway = rng.range(-0.08, 0.08);
            for i in 0..levels {
                let t = i as f64 / (levels - 1) as f64;
                let y = 0.12 + t * 0.76;
                let cx = 0.5 + sway * (t * std::f64::consts::PI).sin();
                let wl = rng.range(0.10, 0.34);
                let wr = (wl + rng.range(-0.12, 0.12)).clamp(0.08, 0.36);
                left.push(((cx - wl).clamp(0.10, 0.46), y));
                right.push(((cx + wr).clamp(0.54, 0.90), y));
            }
            let mut poly = left;
            poly.extend(right.into_iter().rev());
            vec![poly]
        }
        NegSubject::GapCluster => {
            // 3 angled bars/blocks positioned to enclose clear negative-space triangles.
            let mut polys = Vec::with_capacity(3);
            let centers = [(0.34, 0.38), (0.64, 0.42), (0.48, 0.68)];
            for (cx, cy) in centers {
                let angle = rng.range(-1.2, 1.2);
                let (s, c) = angle.sin_cos();
                let hw = rng.range(0.16, 0.28);
                let hh = rng.range(0.06, 0.11);
                let ox = cx + rng.range(-0.05, 0.05);
                let oy = cy + rng.range(-0.05, 0.05);
                let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
                    .into_iter()
                    .map(|(lx, ly)| {
                        (
                            (ox + lx * c - ly * s).clamp(0.07, 0.93),
                            (oy + lx * s + ly * c).clamp(0.07, 0.93),
                        )
                    })
                    .collect();
                polys.push(corners);
            }
            polys
        }
    };
    Instance { polygons }
}

fn frame_rect(rect: Rect) -> Rect {
    let pad = (rect.width().min(rect.height()) * 0.08).max(4.0);
    let side = (rect.width() - pad * 2.0)
        .min(rect.height() - pad * 2.0)
        .max(20.0);
    Rect::from_center_size(rect.center(), (side, side))
}

pub(crate) fn paint_reference<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    ctx: PaintCtx,
    inst: &Instance,
    settings: Settings,
    alpha: f32,
) {
    let frame = frame_rect(ctx.rect);
    let lw = ctx.stroke_width * 1.2;
    let map = |(nx, ny): (f64, f64)| {
        Point::new(
            frame.x0 + nx * frame.width(),
            frame.y0 + ny * frame.height(),
        )
    };
    if settings.negative_only {
        p.fill(frame, ctx.ink().with_alpha(alpha * 0.84)).draw();
        for poly in &inst.polygons {
            let pts: Vec<Point> = poly.iter().copied().map(map).collect();
            p.fill(closed_poly(&pts), ctx.colors.surface.with_alpha(alpha))
                .draw();
        }
    } else {
        p.fill(frame, ctx.colors.surface.with_alpha(alpha * 0.9))
            .draw();
        for poly in &inst.polygons {
            let pts: Vec<Point> = poly.iter().copied().map(map).collect();
            p.fill(closed_poly(&pts), ctx.ink().with_alpha(alpha * 0.86))
                .draw();
        }
    }
    draw_grid(
        p,
        frame,
        settings.grid,
        lw,
        ctx.colors.accent.with_alpha(alpha * 0.45),
    );
    p.stroke(
        frame,
        &round_stroke(lw),
        ctx.colors.hairline.with_alpha(alpha),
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
    let frame = frame_rect(ctx.rect);
    let lw = ctx.stroke_width * 1.3;
    let map = |(nx, ny): (f64, f64)| {
        Point::new(
            frame.x0 + nx * frame.width(),
            frame.y0 + ny * frame.height(),
        )
    };
    let accent = ctx.guide_accent(opts.opacity);
    for poly in &inst.polygons {
        let pts: Vec<Point> = poly.iter().copied().map(map).collect();
        let path = closed_poly(&pts);
        p.fill(&path, accent.with_alpha(opts.opacity * 0.22)).draw();
        p.stroke(&path, &round_stroke(lw * 1.15), accent).draw();
    }
    if opts.show_construction {
        let grid = if settings.grid == GridHint::Off {
            GridHint::Halves
        } else {
            settings.grid
        };
        draw_grid(
            p,
            frame,
            grid,
            lw * 0.85,
            accent.with_alpha(opts.opacity * 0.55),
        );
        p.stroke(
            frame,
            &dashed_stroke(lw * 0.85, lw * 3.5, lw * 2.5),
            accent.with_alpha(opts.opacity * 0.65),
        )
        .draw();
    }
}

pub(crate) fn paint_thumb<S: PaintSink + ?Sized>(p: &mut Painter<'_, S>, ctx: PaintCtx) {
    let inst = generate(
        0x9988_7711,
        Settings {
            subject: NegSubject::GapCluster,
            grid: GridHint::Halves,
            negative_only: false,
        },
    );
    paint_reference(
        p,
        ctx,
        &inst,
        Settings {
            subject: NegSubject::GapCluster,
            grid: GridHint::Halves,
            negative_only: false,
        },
        0.94,
    );
}

fn draw_grid<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    frame: Rect,
    grid: GridHint,
    lw: f64,
    color: xilem::Color,
) {
    let divs: &[f64] = match grid {
        GridHint::Off => return,
        GridHint::Halves => &[0.5],
        GridHint::Thirds => &[1.0 / 3.0, 2.0 / 3.0],
    };
    for &t in divs {
        let x = frame.x0 + frame.width() * t;
        let y = frame.y0 + frame.height() * t;
        p.stroke(
            Line::new((x, frame.y0), (x, frame.y1)),
            &dashed_stroke(lw * 0.8, lw * 2.5, lw * 2.5),
            color,
        )
        .draw();
        p.stroke(
            Line::new((frame.x0, y), (frame.x1, y)),
            &dashed_stroke(lw * 0.8, lw * 2.5, lw * 2.5),
            color,
        )
        .draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_space_stays_in_unit_bounds() {
        for subject in [
            NegSubject::AngularCutouts,
            NegSubject::VesselProfile,
            NegSubject::GapCluster,
        ] {
            for seed in 0..100 {
                let inst = generate(
                    seed,
                    Settings {
                        subject,
                        grid: GridHint::Off,
                        negative_only: false,
                    },
                );
                assert!(!inst.polygons.is_empty());
                for poly in inst.polygons {
                    assert!(poly.len() >= 4);
                    for (x, y) in poly {
                        assert!((0.0..=1.0).contains(&x));
                        assert!((0.0..=1.0).contains(&y));
                    }
                }
            }
        }
    }
}
