use std::f64::consts::{PI, TAU};

use xilem::{
    core::memoize,
    kurbo::{Affine, Point, Size},
    masonry::imaging::Painter,
    view::{canvas, text_input},
};

use crate::{
    brush::{Brush, Category, Quality, Tip},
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
    lo: f64,
    hi: f64,
    change: fn(&mut Brush, u32),
) -> impl WidgetView<App> {
    flex_row((
        sized_box(label(name).text_size(13.).color(MUTED)).width(88.px()),
        slider(lo, hi, value as f64, move |app: &mut App, v| {
            adjust(app, |b| change(b, v.round() as u32))
        })
        .step(1.)
        .flex(1.),
        sized_box(label(value.to_string()).text_size(13.).color(FG)).width(32.px()),
    ))
    .gap(12.px())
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
    s.brush = brush;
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
        canvas(move |app: &mut App, _, scene, size| {
            let scale = (size.width / SAMPLE_SIZE.width).min(size.height / SAMPLE_SIZE.height);
            if scale <= 0. {
                return;
            }
            let origin = size.to_rect().center().to_vec2();
            let transform = Affine::translate(origin)
                * Affine::scale(scale)
                * Affine::translate(-SAMPLE_SIZE.to_rect().center().to_vec2());
            let (document, images) = app.previews.get(brush);
            images.draw(
                &mut Painter::new(scene),
                document,
                transform,
                size.to_rect(),
            );
        })
        .alt_text(name.clone())
    })
}

pub(super) fn content(app: &App, brush: Brush) -> impl WidgetView<App> + use<> {
    let tips = [
        (Tip::Round, "Round"),
        (Tip::Pencil, "Pencil"),
        (Tip::Nib, "Nib"),
        (Tip::Wash, "Wash"),
        (Tip::Flat, "Flat"),
        (Tip::Air, "Air"),
        (Tip::Pastel, "Pastel"),
        (Tip::Rake, "Rake"),
        (Tip::Lock, "Lock"),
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
                        control(name, brush.tip == tip, move |a| {
                            adjust(a, |b| *b = b.preset(tip))
                        })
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
        532.,
        flex_col((
            flex_row((
                label("Create brush").text_size(19.).color(FG),
                FlexSpacer::Flex(1.),
                (app.test_pad.manual && app.test_pad.can_replay()).then(|| {
                    control("Replay", false, move |a| {
                        if let Err(error) = a.test_pad.replay(brush) {
                            a.notice = error.into();
                        }
                    })
                }),
                app.test_pad
                    .manual
                    .then(|| control("Clear", false, |a| a.test_pad.clear())),
                control("Sample", !app.test_pad.manual, |a| {
                    a.test_pad.manual = false;
                    a.test_pad.cancel()
                }),
                control("Draw", app.test_pad.manual, |a| a.test_pad.manual = true),
            )),
            text_input(app.brush_name.clone(), |a: &mut App, v| a.brush_name = v)
                .placeholder("New brush name"),
            tips,
            if app.test_pad.manual {
                try_brush::pad(brush).boxed()
            } else {
                sized_box(preview(brush))
                    .height(80.px())
                    .background_color(BASE)
                    .corner_radius(8.px())
                    .boxed()
            },
            parameter("Size · px", brush.diameter, 1., 128., |b, v| {
                b.diameter = v
            }),
            parameter("Opacity", brush.opacity as u32, 1., 100., |b, v| {
                b.opacity = v as u8
            }),
            parameter("Hardness", brush.hardness as u32, 0., 100., |b, v| {
                b.hardness = v as u8
            }),
            parameter("Pressure", brush.sensitivity as u32, 0., 100., |b, v| {
                b.sensitivity = v as u8
            }),
            parameter("Grain", brush.grain as u32, 0., 100., |b, v| {
                b.grain = v as u8
            }),
            parameter("Stabilize", brush.smoothing as u32, 0., 100., |b, v| {
                b.smoothing = v as u8
            }),
            flex_row(quality).gap(6.px()),
            label(app.notice.clone()).text_size(13.).color(MINT),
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
