use super::*;
use crate::{
    brush::{Brush, Quality, Tip},
    document::Document,
    editor::Session,
};
use xilem::{kurbo::Point, view::canvas};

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

// Use the real stroke accumulator, including pressure, grain and opacity.
fn sample(brush: Brush) -> Document {
    let mut s = Session::new(Document::new("Preview".into(), 324, 108).unwrap());
    s.brush = brush;
    for i in 0..=72 {
        let t = i as f64 / 72.;
        let p = Point::new(
            26. + 272. * t,
            54. - (t * std::f64::consts::TAU).sin() * 23.,
        );
        let pressure = (t * std::f64::consts::PI).sin().max(0.04);
        if i == 0 {
            s.begin_pressure(p, pressure).unwrap();
        } else {
            s.extend_pressure(p, pressure).unwrap();
        }
    }
    s.finish_sample();
    s.document
}

mod cache;
pub(in crate::app) use cache::PreviewCache;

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
    xilem::core::memoize((brush, name), |(brush, name)| {
        let brush = *brush;
        canvas(move |app: &mut App, _, scene, size| {
            use xilem::{kurbo::Affine, masonry::imaging::Painter};
            let scale = (size.width / 324.).min(size.height / 108.);
            if scale <= 0. {
                return;
            }
            let origin = size.to_rect().center().to_vec2();
            let transform =
                Affine::translate(origin) * Affine::scale(scale) * Affine::translate((-162., -54.));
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

pub(super) fn grid(app: &App) -> impl WidgetView<App> + use<> {
    use crate::brush::Shelf;
    let shelf = &app.shelf;
    let start = shelf.page * Shelf::PAGE_SIZE;
    use crate::brush::Category::*;
    let categories = [
        ("All", None),
        ("Ink", Some(Ink)),
        ("Sketch", Some(Sketch)),
        ("Paint", Some(Paint)),
        ("Tone", Some(Tone)),
        ("Hair", Some(Hair)),
        ("Mine", Some(Custom)),
    ];
    let filters = categories
        .into_iter()
        .map(|(name, category)| {
            control(name, shelf.category == category, move |a| {
                a.shelf.filter(category)
            })
        })
        .collect::<Vec<_>>();
    let page = shelf
        .filtered()
        .skip(start)
        .take(Shelf::PAGE_SIZE)
        .collect::<Vec<_>>();
    let rows = page
        .chunks(3)
        .map(|row| {
            let cells = row
                .iter()
                .map(|&(index, recipe)| {
                    let selected = shelf.active == index;
                    let ink = if selected { MINT } else { FG };
                    let settings = if selected {
                        app.editor.session.brush
                    } else {
                        shelf.saved_brush(index)
                    };
                    let working = settings.diameter;
                    let size = if working == recipe.brush.diameter {
                        format!("{working} px")
                    } else {
                        format!("{working} px · base {}", recipe.brush.diameter)
                    };
                    let name = recipe.name.chars().take(16).collect::<String>();
                    button(
                        flex_col((
                            sized_box(preview(settings)).height(47.px()),
                            label(name).text_size(13.).color(ink),
                            label(size).text_size(11.).color(MUTED),
                        ))
                        .cross_axis_alignment(CrossAxisAlignment::Stretch)
                        .gap(2.px()),
                        move |a: &mut App| a.select_brush(index),
                    )
                    .background_color(if selected { ACTIVE } else { RAISED })
                    .border(if selected { MINT } else { RAISED }, 1.px())
                    .corner_radius(10.px())
                    .padding(9.px())
                    .dims((141.px(), 103.px()))
                })
                .collect::<Vec<_>>();
            flex_row(cells).gap(8.px())
        })
        .collect::<Vec<_>>();
    dialog(
        504.,
        flex_col((
            flex_row((
                label("Brush library").text_size(19.).color(FG),
                label(shelf.entries().len().to_string())
                    .text_size(13.)
                    .color(MUTED),
                FlexSpacer::Flex(1.),
                control("Close", false, cancel),
            )),
            flex_row(filters).gap(4.px()),
            page.is_empty().then(|| {
                label("Create a brush to save it here.")
                    .text_size(13.)
                    .color(MUTED)
            }),
            rows,
            FlexSpacer::Flex(1.),
            flex_row((
                (shelf.pages() > 1).then(|| {
                    control("Prev", false, |a| {
                        a.shelf.page = a.shelf.page.saturating_sub(1)
                    })
                }),
                label(format!("Page {} / {}", shelf.page + 1, shelf.pages()))
                    .text_size(13.)
                    .color(MUTED),
                (shelf.pages() > 1).then(|| {
                    control("Next", false, |a| {
                        a.shelf.page = (a.shelf.page + 1).min(a.shelf.pages() - 1)
                    })
                }),
                FlexSpacer::Flex(1.),
                control("+ Create brush", true, |a| a.run_key(Studio)),
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(8.px()),
    )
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
            xilem::view::text_input(app.brush_name.clone(), |a: &mut App, v| a.brush_name = v)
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

#[cfg(test)]
mod tests;
