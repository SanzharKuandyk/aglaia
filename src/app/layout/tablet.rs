use xilem::{
    kurbo::{BezPath, Circle, Line, Stroke},
    masonry::{core::PointerType, imaging::Painter},
    view::canvas,
};

use crate::{
    app::tablet::{Calibration, Curve, Response, TouchMode},
    brush::{Brush as BrushSettings, Tip},
    workspace::Request,
};

use super::*;

const GOLD: Color = Color::from_rgb8(250, 191, 107);

pub(super) fn status(app: &App) -> impl WidgetView<App> + use<> {
    let active = app.pen.source == Some(PointerType::Pen);
    let enabled = app.pen.settings.curve != Response::Fixed;
    let (caption, tint) = match (active, enabled) {
        (_, false) => ("Fixed", GOLD),
        (true, _) => ("Stylus", accent()),
        _ => ("Pen", FG),
    };
    button(
        flex_row((
            sized_box(icons::tinted(
                Icon::Pressure,
                "Pen pressure and touch",
                tint,
            ))
            .dims(17.px()),
            app.viewport.roomy.then(|| {
                label(caption)
                    .text_size(12.)
                    .color(if enabled { FG } else { GOLD })
            }),
        ))
        .gap(5.px()),
        |a: &mut App| a.dispatch(Tablet),
    )
    .height(27.px())
    .padding(Padding::from_vh(4.px(), 5.px()))
    .corner_radius(6.px())
    .border_width(0.px())
    .background_color(if active && enabled {
        selected_bg()
    } else {
        panel_bg()
    })
}

fn graph(curve: bool, height: f64) -> impl WidgetView<App> {
    let tint = accent();
    let title = if curve {
        "Pressure response   ·   In → Out"
    } else {
        "Pen pressure   ·   Last 3 strokes"
    };
    flex_col((
        label(title).text_size(12.).color(MUTED),
        sized_box(
            canvas(move |app: &mut App, _, scene, size| {
                let mut painter = Painter::new(scene);
                painter.fill_rect(size.to_rect(), BASE);
                let bounds = size.to_rect().inset(-9.);
                let at = |x: f64, y: f64| {
                    (
                        bounds.x0 + bounds.width() * x,
                        bounds.y1 - bounds.height() * y,
                    )
                };
                for p in [0., 0.25, 0.5, 0.75, 1.] {
                    for line in [
                        Line::new(at(0., p), at(1., p)),
                        Line::new(at(p, 0.), at(p, 1.)),
                    ] {
                        painter.stroke(line, &Stroke::new(1.), RAISED).draw();
                    }
                }
                let stroke = Stroke::new(1.8);
                if curve {
                    painter
                        .stroke(Line::new(at(0., 0.), at(1., 1.)), &Stroke::new(1.), MUTED)
                        .draw();
                    let response = app.pen.draft.curve;
                    let mut path = BezPath::new();
                    path.move_to(at(0., response.map(0.)));
                    for n in 1..=100 {
                        let pressure = f64::from(n) / 100.;
                        path.line_to(at(pressure, response.map(pressure)));
                    }
                    painter.stroke(path, &stroke, tint).draw();
                    let input = app.brushes.test_pad.pressure;
                    painter
                        .fill(Circle::new(at(input, response.map(input)), 4.), tint)
                        .draw();
                } else {
                    let history = &app.brushes.test_pad.calibration;
                    let count = history.traces().count().max(1) as f64;
                    for (i, samples) in history.traces().enumerate() {
                        let span = samples.len().saturating_sub(1).max(1) as f64;
                        let mut path = BezPath::new();
                        for (j, &sample) in samples.iter().enumerate() {
                            let x = (i as f64 + (j as f64 / span) * 0.96) / count;
                            let point = at(x, f64::from(sample) / 100.);
                            if j == 0 {
                                path.move_to(point)
                            } else {
                                path.line_to(point)
                            }
                        }
                        painter.stroke(path, &stroke, GOLD).draw();
                    }
                }
            })
            .alt_text(title),
        )
        .height(height.px())
        .corner_radius(6.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(4.px())
}

fn response(app: &App) -> impl WidgetView<App> + use<> {
    let current = app.pen.draft.curve;
    let presets = [
        ("Soft", Response::Soft),
        ("Linear", Response::Linear),
        ("Firm", Response::Firm),
        ("Fixed", Response::Fixed),
    ]
    .into_iter()
    .map(|(name, curve)| {
        control(name, current == curve, move |a| {
            a.pen.draft.curve = curve;
            a.notice.clear()
        })
        .flex(1.)
    })
    .collect::<Vec<_>>();
    let values = current.controls();
    let params = [
        ("Midpoint", values.midpoint, Curve::MIDPOINT),
        ("Full pressure at", values.full, Curve::FULL),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (label_text, value, range))| {
        let range = u32::from(*range.start())..=u32::from(*range.end());
        scrub(label_text, u32::from(value), range, "%", move |a, v| {
            let mut curve = a.pen.draft.curve.controls();
            if i == 0 {
                curve.midpoint = v as u8
            } else {
                curve.full = v as u8
            }
            a.pen.draft.curve = Response::Custom(curve);
            a.notice.clear();
        })
        .height(28.px())
        .flex(1.)
    })
    .collect::<Vec<_>>();
    flex_col((flex_row(presets).gap(6.px()), flex_row(params).gap(16.px())))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(8.px())
}

fn touch(app: &App) -> impl WidgetView<App> + use<> {
    let settings = app.pen.draft;
    let modes = [
        ("Navigate", TouchMode::Navigate),
        ("Draw", TouchMode::Draw),
        ("As pen", TouchMode::AsPen),
        ("Ignore", TouchMode::Ignore),
    ]
    .into_iter()
    .map(|(name, mode)| {
        control(name, settings.touch == mode, move |a| {
            a.pen.draft.touch = mode
        })
        .flex(1.)
    })
    .collect::<Vec<_>>();
    flex_row((
        label("Touch").text_size(12.).color(MUTED),
        modes,
        control("Rotate", settings.rotate, |a| {
            a.pen.draft.rotate = !a.pen.draft.rotate
        }),
    ))
    .gap(6.px())
}

fn calibrate(a: &mut App) {
    if let Some(curve) = a.brushes.test_pad.calibration.suggestion() {
        a.pen.draft.curve = Response::Custom(curve);
        a.notice = "Fitted to your strokes. Try another stroke before applying.".into();
    } else {
        a.notice = "Vary pressure from light to firm on each of three strokes.".into();
    }
}

fn apply(a: &mut App) {
    let data = a.pen.apply();
    cancel(a);
    if !a
        .io
        .jobs
        .as_ref()
        .is_some_and(|tx| tx.send(Request::WriteTablet(data)).is_ok())
    {
        a.notice = "Pen settings available this session only".into();
    }
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let count = app.brushes.test_pad.calibration.count();
    let curve = app.pen.draft.curve;
    let pressure = app.brushes.test_pad.pressure;
    let source = match app.pen.source {
        Some(PointerType::Pen) => "Stylus",
        Some(PointerType::Mouse) => "Mouse",
        Some(PointerType::Touch) => "Touch",
        _ => "No input yet",
    };
    // Leave the footer and modal insets intact even at the minimum window height.
    let width = (app.viewport.width - 32.).clamp(488., 792.);
    let extra = (app.viewport.height - 560.).clamp(0., 280.);
    let graph_height = 90. + extra * 0.35;
    let pad_height = 82. + extra * 0.32;
    let hint = if !app.notice.is_empty() {
        app.notice.as_str()
    } else if app.pen.source == Some(PointerType::Mouse) {
        "Mouse previews ink only. Use a pressure pen to calibrate."
    } else if app.pen.source == Some(PointerType::Touch) && app.pen.draft.touch != TouchMode::AsPen
    {
        "Pen reported as touch? Choose As pen and test again."
    } else if count == Calibration::STROKES {
        "Choose Fit curve, then draw again to check the response."
    } else if matches!(curve, Response::Fixed) {
        "Fixed sends full pressure. Choose Linear to restore pen response."
    } else if matches!(curve, Response::Custom(_)) {
        "Custom curve. Midpoint sets output at half of the full input range."
    } else {
        "Draw 3 strokes here. Start lightly and press harder on each stroke."
    };
    modal(
        width,
        Dim::MaxContent,
        flex_col((
            flex_row((
                label("Pen & touch").text_size(18.).color(FG),
                FlexSpacer::Flex(1.),
                label(format!("Last input   ·   {source}"))
                    .text_size(12.)
                    .color(MUTED),
            )),
            flex_row((
                graph(true, graph_height).flex(1.),
                graph(false, graph_height).flex(1.),
            ))
            .gap(14.px()),
            response(app),
            flex_row((
                label("Test pad").text_size(13.).color(FG),
                label(hint.to_owned()).text_size(12.).color(MUTED).flex(1.),
            ))
            .gap(10.px()),
            try_brush::drawing_pad(
                BrushSettings::default().preset(Tip::Nib),
                pad_height,
                count == 0 && pressure == 0.,
                app.pen.draft.touch,
            ),
            flex_row((
                label(format!("{} / {} strokes", count, Calibration::STROKES))
                    .text_size(12.)
                    .color(FG),
                label(format!(
                    "In {:.0}%   →   Out {:.0}%",
                    pressure * 100.,
                    curve.map(pressure) * 100.
                ))
                .text_size(12.)
                .color(accent()),
                FlexSpacer::Flex(1.),
                control("Clear", false, |a| {
                    a.brushes.test_pad.clear();
                    a.notice.clear()
                }),
                action(
                    "Fit curve",
                    if count == Calibration::STROKES {
                        accent()
                    } else {
                        RAISED
                    },
                    count == Calibration::STROKES,
                    count < Calibration::STROKES,
                    calibrate,
                ),
            ))
            .gap(8.px()),
            touch(app),
            label(match app.pen.draft.touch {
                TouchMode::Navigate => "One finger pans. Pinch with two fingers to zoom.",
                TouchMode::Draw => "One finger draws. Two fingers move the view.",
                TouchMode::AsPen => "Treat touch as a pen. Finger gestures are disabled.",
                TouchMode::Ignore => "The canvas ignores touch contacts.",
            })
            .text_size(12.)
            .color(MUTED),
            flex_row((
                control("Cancel", false, cancel),
                FlexSpacer::Flex(1.),
                control("Apply", true, apply),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap((6. + extra / 40.).px()),
    )
}
