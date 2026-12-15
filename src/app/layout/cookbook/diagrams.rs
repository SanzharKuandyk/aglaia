//! Native GPU vector mini-illustrations for Cookbook tool, layer and workflow cards.
//! Each diagram adapts cleanly to the active color theme with zero external image assets.

use xilem::{
    Color, WidgetView,
    core::memoize,
    kurbo::{BezPath, Cap, Circle, Join, Line, Point, Rect, RoundedRect, Shape, Stroke},
    masonry::imaging::{PaintSink, Painter},
    view::canvas,
};

use super::super::{App, BASE, FG, MUTED, accent, hairline, selected_bg};
use super::entries::Illustration;

pub(super) fn view(kind: Illustration) -> impl WidgetView<App> + use<> {
    let acc = accent();
    let sel = selected_bg();
    let line = hairline();
    memoize((kind, acc, sel, line), |&(kind, acc, sel, line)| {
        canvas(move |_: &mut App, _, scene, size| {
            let mut p = Painter::new(scene);
            let rect = size.to_rect();
            p.push_fill_clip(rect);
            p.fill_rect(rect, BASE);
            draw(&mut p, kind, rect, acc, sel, line, FG, MUTED);
            p.pop_clip();
        })
        .alt_text("Cookbook diagram")
    })
}

#[allow(clippy::too_many_arguments)]
fn draw<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    kind: Illustration,
    r: Rect,
    acc: Color,
    sel: Color,
    line: Color,
    fg: Color,
    muted: Color,
) {
    let w = r.width();
    let h = r.height();
    let cx = r.center().x;
    let cy = r.center().y;
    let round = |width| {
        Stroke::new(width)
            .with_caps(Cap::Round)
            .with_join(Join::Round)
    };
    let dashed = |width| {
        Stroke::new(width)
            .with_caps(Cap::Round)
            .with_dashes(0., [4., 3.])
    };

    match kind {
        Illustration::SmartFill => {
            // Soft filled interior inside a broken ink outline with a gap-closure bridge.
            let c = Point::new(cx - 14., cy + 1.);
            let rad = (h * 0.34).min(24.);
            p.fill(Circle::new(c, rad - 1.5), acc.with_alpha(0.32))
                .draw();
            let mut ink = BezPath::new();
            ink.move_to((c.x + rad * 0.85, c.y - rad * 0.52));
            ink.curve_to(
                (c.x + rad * 0.2, c.y - rad * 1.18),
                (c.x - rad * 1.15, c.y - rad * 0.7),
                (c.x - rad, c.y + rad * 0.1),
            );
            ink.curve_to(
                (c.x - rad * 0.9, c.y + rad * 1.05),
                (c.x + rad * 0.4, c.y + rad * 1.18),
                (c.x + rad * 0.92, c.y + rad * 0.38),
            );
            p.stroke(&ink, &round(2.0), fg).draw();
            // Highlighted gap closure segment on the open right arc.
            let bridge = Line::new(
                (c.x + rad * 0.85, c.y - rad * 0.52),
                (c.x + rad * 0.92, c.y + rad * 0.38),
            );
            p.stroke(bridge, &dashed(1.6), acc).draw();
            // Reference flag indicator on right.
            let fx = cx + rad + 18.;
            let mut flag = BezPath::new();
            flag.move_to((fx, cy + 14.));
            flag.line_to((fx, cy - 13.));
            flag.line_to((fx + 16., cy - 9.));
            flag.line_to((fx, cy - 3.));
            p.fill(&flag, acc.with_alpha(0.28)).draw();
            p.stroke(&flag, &round(1.5), acc).draw();
        }
        Illustration::Transform => {
            let box_r = Rect::from_center_size((cx, cy + 3.), (w * 0.42, h * 0.54));
            p.fill(box_r.to_rounded_rect(3.), acc.with_alpha(0.14))
                .draw();
            p.stroke(box_r, &dashed(1.3), acc).draw();
            let stem = Line::new((cx, box_r.y0), (cx, box_r.y0 - 11.));
            p.stroke(stem, &round(1.3), acc).draw();
            p.fill(Circle::new((cx, box_r.y0 - 13.), 3.2), fg).draw();
            p.stroke(Circle::new((cx, box_r.y0 - 13.), 3.2), &round(1.1), acc)
                .draw();
            for (hx, hy) in [
                (box_r.x0, box_r.y0),
                (cx, box_r.y0),
                (box_r.x1, box_r.y0),
                (box_r.x0, box_r.center().y),
                (box_r.x1, box_r.center().y),
                (box_r.x0, box_r.y1),
                (cx, box_r.y1),
                (box_r.x1, box_r.y1),
            ] {
                let h_rect = Rect::from_center_size((hx, hy), (5.5, 5.5));
                p.fill(h_rect, fg).draw();
                p.stroke(h_rect, &round(1.0), acc).draw();
            }
        }
        Illustration::Liquify => {
            // Subtle warped grid + push ring + arrow.
            for i in -2_i32..=2 {
                let x = cx + i as f64 * 22.;
                let mut v = BezPath::new();
                v.move_to((x, r.y0 + 10.));
                let push = if i == 0 {
                    12.
                } else if i.abs() == 1 {
                    6.
                } else {
                    0.
                };
                v.quad_to((x + push, cy), (x, r.y1 - 10.));
                p.stroke(&v, &round(1.1), line).draw();
            }
            let ring_c = Point::new(cx + 8., cy);
            p.fill(Circle::new(ring_c, 18.), acc.with_alpha(0.14))
                .draw();
            p.stroke(Circle::new(ring_c, 18.), &dashed(1.4), acc).draw();
            let arrow = Line::new((ring_c.x - 7., ring_c.y), (ring_c.x + 9., ring_c.y - 3.));
            p.stroke(arrow, &round(2.0), fg).draw();
            let mut head = BezPath::new();
            head.move_to((ring_c.x + 4., ring_c.y - 7.));
            head.line_to((ring_c.x + 10., ring_c.y - 3.));
            head.line_to((ring_c.x + 5., ring_c.y + 2.));
            p.stroke(&head, &round(1.8), fg).draw();
        }
        Illustration::Finish => {
            // Tone curve box + warm/cool gradient preview bar.
            let gx0 = cx - 54.;
            let gy0 = cy - 22.;
            let gw = 66.;
            let gh = 44.;
            let graph = Rect::from_origin_size((gx0, gy0), (gw, gh));
            p.stroke(graph.to_rounded_rect(4.), &round(1.1), line)
                .draw();
            let diag = Line::new((gx0, gy0 + gh), (gx0 + gw, gy0));
            p.stroke(diag, &dashed(1.0), muted.with_alpha(0.45)).draw();
            let mut curve = BezPath::new();
            curve.move_to((gx0, gy0 + gh));
            curve.curve_to(
                (gx0 + gw * 0.35, gy0 + gh * 0.92),
                (gx0 + gw * 0.65, gy0 + gh * 0.08),
                (gx0 + gw, gy0),
            );
            p.stroke(&curve, &round(2.0), acc).draw();
            // Three gradient map stops on right.
            let stops = [
                Color::from_rgb8(42, 62, 108),
                acc,
                Color::from_rgb8(244, 188, 128),
            ];
            for (i, color) in stops.into_iter().enumerate() {
                let chip = RoundedRect::new(
                    gx0 + gw + 12.,
                    gy0 + i as f64 * 15.,
                    gx0 + gw + 42.,
                    gy0 + i as f64 * 15. + 11.,
                    3.,
                );
                p.fill(chip, color).draw();
            }
        }
        Illustration::VectorInk => {
            let p0 = Point::new(cx - 56., cy + 12.);
            let c1 = Point::new(cx - 24., cy - 26.);
            let c2 = Point::new(cx + 22., cy + 26.);
            let p1 = Point::new(cx + 56., cy - 12.);
            let mut path = BezPath::new();
            path.move_to(p0);
            path.curve_to(c1, c2, p1);
            p.stroke(&path, &round(2.4), fg).draw();
            p.stroke(Line::new(p0, c1), &round(1.1), acc.with_alpha(0.7))
                .draw();
            p.stroke(Line::new(p1, c2), &round(1.1), acc.with_alpha(0.7))
                .draw();
            for pt in [p0, p1] {
                let sq = Rect::from_center_size(pt, (6., 6.));
                p.fill(sq, acc).draw();
            }
            for pt in [c1, c2] {
                p.fill(Circle::new(pt, 3.), BASE).draw();
                p.stroke(Circle::new(pt, 3.), &round(1.3), acc).draw();
            }
        }
        Illustration::Reference => {
            let canvas_r = RoundedRect::new(cx - 58., cy - 22., cx + 18., cy + 22., 4.);
            p.fill(canvas_r, fg.with_alpha(0.1)).draw();
            p.stroke(canvas_r, &round(1.1), line).draw();
            // Floating reference card overlapping top-right.
            let card = RoundedRect::new(cx + 4., cy - 25., cx + 60., cy + 17., 5.);
            p.fill(card, sel).draw();
            p.stroke(card, &round(1.4), acc).draw();
            p.fill(Circle::new((cx + 22., cy - 10.), 6.), acc.with_alpha(0.65))
                .draw();
            let mut hill = BezPath::new();
            hill.move_to((cx + 10., cy + 12.));
            hill.line_to((cx + 28., cy - 2.));
            hill.line_to((cx + 42., cy + 7.));
            hill.line_to((cx + 54., cy + 12.));
            hill.close_path();
            p.fill(&hill, acc.with_alpha(0.35)).draw();
        }
        Illustration::Folders => {
            let x0 = cx - 56.;
            let top = RoundedRect::new(x0, cy - 23., x0 + 112., cy - 6., 4.);
            p.fill(top, sel).draw();
            p.stroke(top, &round(1.2), acc).draw();
            // Mini folder outline + eye indicator
            let mut fold = BezPath::new();
            fold.move_to((x0 + 8., cy - 18.));
            fold.line_to((x0 + 14., cy - 18.));
            fold.line_to((x0 + 16., cy - 16.));
            fold.line_to((x0 + 22., cy - 16.));
            fold.line_to((x0 + 22., cy - 10.));
            fold.line_to((x0 + 8., cy - 10.));
            fold.close_path();
            p.stroke(&fold, &round(1.2), acc).draw();
            for row in 0..2 {
                let y = cy + row as f64 * 14.;
                let child = RoundedRect::new(x0 + 18., y, x0 + 112., y + 11., 3.);
                p.fill(child, fg.with_alpha(0.08)).draw();
                p.stroke(child, &round(1.0), line).draw();
            }
            p.stroke(
                Line::new((x0 + 10., cy - 5.), (x0 + 10., cy + 20.)),
                &round(1.3),
                acc,
            )
            .draw();
        }
        Illustration::Clipping => {
            let c = Point::new(cx - 10., cy);
            let rad = 21.;
            p.fill(Circle::new(c, rad), acc.with_alpha(0.28)).draw();
            p.stroke(Circle::new(c, rad), &round(1.5), fg.with_alpha(0.8))
                .draw();
            // Highlight band clipped inside the circle's right half.
            p.push_fill_clip(Circle::new(c, rad - 1.).to_path(0.25));
            let stripe = RoundedRect::new(c.x + 2., c.y - rad, c.x + rad + 4., c.y + rad, 2.);
            p.fill(stripe, acc.with_alpha(0.85)).draw();
            p.pop_clip();
            // Small clip arrow on the right.
            let ax = cx + 28.;
            let mut arrow = BezPath::new();
            arrow.move_to((ax, cy - 12.));
            arrow.line_to((ax, cy + 4.));
            arrow.line_to((ax + 12., cy + 4.));
            p.stroke(&arrow, &round(1.6), acc).draw();
        }
        Illustration::AlphaLock => {
            // Subtle checkerboard behind a solid shape tinted with a clean gradient band.
            let box_r = Rect::from_center_size((cx, cy), (88., 44.));
            let cell = 8.;
            for row in 0..6 {
                for col in 0..11 {
                    if (row + col) % 2 == 0 {
                        let sq = Rect::from_origin_size(
                            (box_r.x0 + col as f64 * cell, box_r.y0 + row as f64 * cell),
                            (cell, cell),
                        )
                        .intersect(box_r);
                        p.fill(sq, fg.with_alpha(0.07)).draw();
                    }
                }
            }
            let shape = Circle::new((cx, cy), 17.);
            p.fill(shape, fg.with_alpha(0.75)).draw();
            p.push_fill_clip(shape.to_path(0.25));
            p.fill(Rect::new(cx - 2., cy - 20., cx + 20., cy + 20.), acc)
                .draw();
            p.pop_clip();
        }
        Illustration::ValueExport => {
            // Split color vs grayscale card + stacked layers for PSD.
            let left = RoundedRect::new(cx - 56., cy - 20., cx - 22., cy + 20., (4., 0., 0., 4.));
            let mid = RoundedRect::new(cx - 22., cy - 20., cx + 10., cy + 20., (0., 4., 4., 0.));
            p.fill(left, Color::from_rgb8(216, 118, 86)).draw();
            p.fill(mid, Color::from_rgb8(146, 146, 146)).draw();
            p.stroke(
                RoundedRect::new(cx - 56., cy - 20., cx + 10., cy + 20., 4.),
                &round(1.1),
                line,
            )
            .draw();
            // Stacked PSD planes on right.
            for i in 0..3 {
                let dy = cy + 12. - i as f64 * 10.;
                let mut plane = BezPath::new();
                plane.move_to((cx + 22., dy));
                plane.line_to((cx + 42., dy - 7.));
                plane.line_to((cx + 62., dy));
                plane.line_to((cx + 42., dy + 7.));
                plane.close_path();
                p.fill(&plane, if i == 2 { acc.with_alpha(0.5) } else { sel })
                    .draw();
                p.stroke(&plane, &round(1.2), if i == 2 { acc } else { line })
                    .draw();
            }
        }
        Illustration::QuickMenu => {
            p.stroke(Circle::new((cx - 34., cy), 11.), &round(1.4), fg)
                .draw();
            p.fill(Circle::new((cx - 34., cy), 2.), acc).draw();
            let card = RoundedRect::new(cx - 10., cy - 22., cx + 56., cy + 22., 5.);
            p.fill(card, sel).draw();
            p.stroke(card, &round(1.3), acc).draw();
            for row in 0..2 {
                for col in 0..2 {
                    let tile = RoundedRect::new(
                        cx - 4. + col as f64 * 28.,
                        cy - 16. + row as f64 * 13.,
                        cx + 20. + col as f64 * 28.,
                        cy - 7. + row as f64 * 13.,
                        2.5,
                    );
                    p.fill(
                        tile,
                        fg.with_alpha(if row == 0 && col == 1 { 0.35 } else { 0.14 }),
                    )
                    .draw();
                }
            }
            for i in 0..5 {
                let sw = RoundedRect::new(
                    cx - 4. + i as f64 * 11.,
                    cy + 11.,
                    cx + 4. + i as f64 * 11.,
                    cy + 17.,
                    2.,
                );
                p.fill(sw, acc.with_alpha(0.35 + i as f32 * 0.14)).draw();
            }
        }
        Illustration::HoldNav => {
            // Rotated mini page + pan arrows.
            let mut page = BezPath::new();
            page.move_to((cx - 22., cy - 18.));
            page.line_to((cx + 28., cy - 12.));
            page.line_to((cx + 22., cy + 18.));
            page.line_to((cx - 28., cy + 12.));
            page.close_path();
            p.fill(&page, fg.with_alpha(0.14)).draw();
            p.stroke(&page, &round(1.3), acc).draw();
            p.stroke(
                Line::new((cx - 48., cy), (cx - 34., cy)),
                &round(1.5),
                muted,
            )
            .draw();
            p.stroke(
                Line::new((cx + 34., cy), (cx + 48., cy)),
                &round(1.5),
                muted,
            )
            .draw();
        }
        Illustration::StrokeSpeed => {
            // Smooth curve over jittery raw stroke + mirror center line.
            let mut raw = BezPath::new();
            raw.move_to((cx - 56., cy + 6.));
            for i in 1..=8 {
                let x = cx - 56. + i as f64 * 14.;
                let y = cy + if i % 2 == 0 { -8. } else { 8. };
                raw.line_to((x, y));
            }
            p.stroke(&raw, &round(1.1), muted.with_alpha(0.4)).draw();
            let mut smooth = BezPath::new();
            smooth.move_to((cx - 56., cy + 6.));
            smooth.curve_to(
                (cx - 18., cy - 16.),
                (cx + 18., cy + 16.),
                (cx + 56., cy - 6.),
            );
            p.stroke(&smooth, &round(2.2), acc).draw();
            p.stroke(
                Line::new((cx, r.y0 + 8.), (cx, r.y1 - 8.)),
                &dashed(1.1),
                fg.with_alpha(0.5),
            )
            .draw();
        }
        Illustration::Macros => {
            // Chained keycaps: [ , ] -> [ C ] -> [ ★ ]
            for i in 0..3 {
                let kx = cx - 52. + i as f64 * 40.;
                let cap = RoundedRect::new(kx, cy - 12., kx + 24., cy + 12., 5.);
                p.fill(cap, if i == 2 { sel } else { fg.with_alpha(0.08) })
                    .draw();
                p.stroke(cap, &round(1.3), if i == 2 { acc } else { line })
                    .draw();
                if i < 2 {
                    p.stroke(
                        Line::new((kx + 27., cy), (kx + 37., cy)),
                        &round(1.4),
                        muted,
                    )
                    .draw();
                }
            }
        }
    }
}
