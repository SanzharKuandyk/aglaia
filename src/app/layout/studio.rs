use std::f64::consts::{FRAC_PI_4, PI, TAU};

use xilem::{
    core::memoize,
    kurbo::{Affine, Point, Size},
    masonry::imaging::Painter,
    view::{canvas, text_input},
};

use crate::{
    app::widgets::{TipOutline, draw_tip_outline},
    brush::{Brush, Category, Quality, Tip},
    config::TOOL_DIAMETER,
    document::Document,
    editor::Session,
};

use super::*;

mod cache;
mod library;
#[cfg(test)]
mod tests;

pub(in crate::app) use cache::PreviewCache;
pub(super) use library::grid;

pub(super) const CATEGORIES: [(&str, Option<Category>); 8] = [
    ("Pencil", Some(Category::Pencils)),
    ("Ink", Some(Category::Ink)),
    ("Paint", Some(Category::Paint)),
    ("Shade", Some(Category::Tone)),
    ("Hair", Some(Category::Hair)),
    ("Dry", Some(Category::Dry)),
    ("Mine", Some(Category::Custom)),
    ("All", None),
];

fn adjust(app: &mut App, change: impl FnOnce(&mut Brush)) {
    if let Overlay::Studio(brush) = &mut app.overlay {
        change(brush)
    }
}

fn parameter(
    name: &'static str,
    value: u32,
    lo: u32,
    hi: u32,
    change: fn(&mut Brush, u32),
) -> impl WidgetView<App> {
    let unit = if name == "Size" { " px" } else { "%" };
    scrub(name, value, lo..=hi, unit, move |app, next| {
        adjust(app, |b| change(b, next))
    })
    .height(22.px())
}

// Give the first and last dabs room to taper. One sine wave shows a
// direction change and the full pressure range in every library card.
const SAMPLE_SIZE: Size = Size::new(324., 108.);
const END_PADDING: f64 = 26.;
const WAVE_HEIGHT: f64 = 23.;
const SAMPLE_STEPS: usize = 72;
const MIN_PRESSURE: f64 = 0.04;

fn sample(brush: Brush) -> Document {
    let mut s = Session::new(
        Document::new(
            "Preview".into(),
            SAMPLE_SIZE.width as u32,
            SAMPLE_SIZE.height as u32,
        )
        .unwrap(),
    );
    let travel = SAMPLE_SIZE.width - 2. * END_PADDING;
    let center = SAMPLE_SIZE.height / 2.;
    // Seed soft color pools behind wet / blender brushes so their mixing shows on the card.
    if brush.is_wet() {
        let mut seed = Brush {
            tip: Tip::Air,
            diameter: 56,
            opacity: 85,
            hardness: 15,
            ink: [110, 148, 212, 255],
            ..Brush::default()
        };
        s.brush = seed;
        let _ = s.begin_pressure((END_PADDING + travel * 0.22, center).into(), 1.);
        let _ = s.extend_pressure((END_PADDING + travel * 0.42, center).into(), 1.);
        s.finish_sample();
        seed.ink = [226, 134, 118, 255];
        s.brush = seed;
        let _ = s.begin_pressure((END_PADDING + travel * 0.56, center).into(), 1.);
        let _ = s.extend_pressure((END_PADDING + travel * 0.78, center).into(), 1.);
        s.finish_sample();
    }
    s.brush = brush;
    // Preview two-color ribbons with a distinct cool-toned secondary fill so the
    // dual-color cross-section reads immediately on dark library cards.
    s.secondary_ink = [108, 152, 212, 255];
    for i in 0..=SAMPLE_STEPS {
        let t = i as f64 / SAMPLE_STEPS as f64;
        let p = Point::new(
            END_PADDING + travel * t,
            center - (t * TAU).sin() * WAVE_HEIGHT,
        );
        let pressure = (t * PI).sin().max(MIN_PRESSURE);
        if i == 0 {
            s.begin_pressure(p, pressure).unwrap();
        } else {
            s.extend_pressure(p, pressure).unwrap();
        }
    }
    s.finish_sample();
    s.document
}

fn preview_brush(brush: Brush) -> Brush {
    Brush {
        ink: [232, 240, 242, 255],
        ..brush
    }
}

pub(super) fn preview(brush: Brush) -> impl WidgetView<App> {
    named_preview(brush, "Pressure stroke".to_owned())
}

pub(super) fn named_preview(brush: Brush, name: String) -> impl WidgetView<App> {
    let brush = preview_brush(brush);
    memoize((brush, name), |(brush, name)| {
        let brush = *brush;
        canvas(move |app: &mut App, ctx, scene, size| {
            let scale = (size.width / SAMPLE_SIZE.width).min(size.height / SAMPLE_SIZE.height);
            if scale <= 0. {
                return;
            }
            let origin = size.to_rect().center().to_vec2();
            let transform = Affine::translate(origin)
                * Affine::scale(scale)
                * Affine::translate(-SAMPLE_SIZE.to_rect().center().to_vec2());
            let (document, images) = app.brushes.previews.get(brush);
            images.draw(
                &mut Painter::new(scene),
                document,
                transform,
                size.to_rect(),
                ctx.scale_factor(),
            );
        })
        .alt_text(name.clone())
    })
}

fn tip_preview(brush: Brush) -> impl WidgetView<App> + use<> {
    let tint = accent();
    let outline = TipOutline::from_brush(brush, 26., 0., true, true);
    let angle = outline.fixed_angle.unwrap_or(FRAC_PI_4);
    sized_box(
        canvas(move |_: &mut App, _, scene, size| {
            let mut painter = Painter::new(scene);
            painter.fill_rect(size.to_rect(), BASE);
            draw_tip_outline(
                &mut painter,
                size.to_rect().center(),
                outline,
                angle,
                0.,
                tint,
                1.4,
            );
        })
        .alt_text("Brush tip outline preview"),
    )
    .dims(80.px())
    .border(hairline(), 1.px())
    .corner_radius(8.px())
}

pub(super) fn content(app: &App, brush: Brush) -> impl WidgetView<App> + use<> {
    let tips = [
        (Tip::Pencil, "Pencil"),
        (Tip::Round, "Round"),
        (Tip::Nib, "Nib"),
        (Tip::Wash, "Wash"),
        (Tip::Flat, "Flat"),
        (Tip::Wedge, "Wedge"),
        (Tip::Air, "Air"),
        (Tip::Bristle, "Bristle"),
        (Tip::Blender, "Blend"),
        (Tip::Pastel, "Pastel"),
        (Tip::Rake, "Rake"),
        (Tip::Lock, "Lock"),
        (Tip::OutlineLock, "Outline"),
        (Tip::ShadeRibbon, "Ribbon"),
        (Tip::Silk, "Silk"),
        (Tip::Shine, "Shine"),
        (Tip::Flick, "Flick"),
    ];
    let tips = tips
        .chunks(6)
        .map(|row| {
            flex_row(
                row.iter()
                    .map(|&(tip, name)| {
                        let active = brush.tip == tip;
                        button(
                            label(name)
                                .text_size(12.)
                                .color(if active { BASE } else { FG }),
                            move |a: &mut App| adjust(a, |b| *b = b.preset(tip)),
                        )
                        .height(26.px())
                        .padding(Padding::from_vh(2.px(), 6.px()))
                        .background_color(if active { accent() } else { raised_bg() })
                        .border_width(0.px())
                        .corner_radius(6.px())
                        .flex(1.)
                    })
                    .collect::<Vec<_>>(),
            )
            .gap(5.px())
        })
        .collect::<Vec<_>>();
    let qualities = [
        (Quality::Fast, "Fast"),
        (Quality::Balanced, "Balanced"),
        (Quality::Fine, "Fine"),
    ];
    let quality = qualities
        .into_iter()
        .map(|(q, name)| {
            control(name, q == brush.quality, move |a| {
                adjust(a, |b| b.quality = q)
            })
            .flex(1.)
        })
        .collect::<Vec<_>>();
    dialog(
        flex_col((
            flex_row((
                label("Create brush").text_size(19.).color(FG),
                FlexSpacer::Flex(1.),
                (app.brushes.test_pad.manual && app.brushes.test_pad.can_replay()).then(|| {
                    control("Replay", false, move |a| {
                        if let Err(error) = a.brushes.test_pad.replay(brush) {
                            a.notice = error.into();
                        }
                    })
                }),
                app.brushes
                    .test_pad
                    .manual
                    .then(|| control("Clear", false, |a| a.brushes.test_pad.clear())),
                control("Sample", !app.brushes.test_pad.manual, |a| {
                    a.brushes.test_pad.manual = false;
                    a.brushes.test_pad.cancel()
                }),
                control("Draw", app.brushes.test_pad.manual, |a| {
                    a.brushes.test_pad.manual = true
                }),
            )),
            text_input(app.brushes.name.clone(), |a: &mut App, v| {
                a.brushes.name = v
            })
            .placeholder("New brush name"),
            tips,
            if app.brushes.test_pad.manual {
                try_brush::pad(brush, app.pen.settings.touch).boxed()
            } else {
                flex_row((
                    tip_preview(brush),
                    sized_box(preview(brush))
                        .height(80.px())
                        .background_color(BASE)
                        .border(hairline(), 1.px())
                        .corner_radius(8.px())
                        .flex(1.),
                ))
                .gap(8.px())
                .boxed()
            },
            flex_row((
                parameter("Size", brush.diameter, 1, *TOOL_DIAMETER.end(), |b, v| {
                    b.diameter = v
                })
                .flex(1.),
                parameter("Hardness", brush.hardness as u32, 0, 100, |b, v| {
                    b.hardness = v as u8
                })
                .flex(1.),
            ))
            .gap(10.px()),
            flex_row((
                parameter("Opacity", brush.opacity as u32, 1, 100, |b, v| {
                    b.opacity = v as u8
                })
                .flex(1.),
                parameter("Flow", brush.flow as u32, 1, 100, |b, v| b.flow = v as u8).flex(1.),
            ))
            .gap(10.px()),
            flex_row((
                parameter("Wet mix", brush.wet as u32, 0, 100, |b, v| b.wet = v as u8).flex(1.),
                parameter("Grain", brush.grain as u32, 0, 100, |b, v| {
                    b.grain = v as u8
                })
                .flex(1.),
            ))
            .gap(10.px()),
            flex_row((
                parameter("Size press.", brush.sensitivity as u32, 0, 100, |b, v| {
                    b.sensitivity = v as u8
                })
                .flex(1.),
                parameter(
                    "Op. press.",
                    brush.opacity_pressure as u32,
                    0,
                    100,
                    |b, v| b.opacity_pressure = v as u8,
                )
                .flex(1.),
            ))
            .gap(10.px()),
            flex_row((
                parameter("Tilt", brush.tilt_shading as u32, 0, 100, |b, v| {
                    b.tilt_shading = v as u8
                })
                .flex(1.),
                parameter("Velocity", brush.velocity_taper as u32, 0, 100, |b, v| {
                    b.velocity_taper = v as u8
                })
                .flex(1.),
            ))
            .gap(10.px()),
            flex_row((
                parameter("Scatter", brush.scatter as u32, 0, 100, |b, v| {
                    b.scatter = v as u8
                })
                .flex(1.),
                parameter("Color jitter", brush.jitter as u32, 0, 100, |b, v| {
                    b.jitter = v as u8
                })
                .flex(1.),
            ))
            .gap(10.px()),
            flex_row((
                parameter("Roundness", brush.roundness as u32, 15, 100, |b, v| {
                    b.roundness = v as u8
                })
                .flex(1.),
                scrub(
                    "Angle",
                    u32::from(brush.angle),
                    0..=180,
                    "°",
                    |app, next| adjust(app, |b| b.angle = next as u16),
                )
                .automatic(brush.angle == 0)
                .height(22.px())
                .flex(1.),
            ))
            .gap(10.px()),
            flex_row((
                parameter("Smoothing", brush.smoothing as u32, 0, 100, |b, v| {
                    b.smoothing = v as u8
                })
                .flex(1.),
                parameter("Edge pool", brush.edge_pool as u32, 0, 100, |b, v| {
                    b.edge_pool = v as u8
                })
                .flex(1.),
            ))
            .gap(10.px()),
            flex_row(quality).gap(6.px()),
            label(if !app.notice.is_empty() {
                app.notice.clone()
            } else if brush.tip.is_ribbon() {
                "Ribbon tips ignore Flow, Wet, Tilt, Scatter, Jitter, Roundness and Angle.".into()
            } else {
                String::new()
            })
            .text_size(13.)
            .color(if app.notice.is_empty() {
                MUTED
            } else {
                accent()
            }),
            flex_row((
                control("Library", false, |a| a.run_key(Brushes)),
                FlexSpacer::Flex(1.),
                control("Cancel", false, cancel),
                control("Save brush", true, move |a| a.create_brush(brush)),
            ))
            .gap(6.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(6.px()),
    )
}
