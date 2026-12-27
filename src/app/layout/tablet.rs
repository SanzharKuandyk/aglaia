use xilem::{
    kurbo::{BezPath, Circle, Line, Point, Rect, Size, Stroke},
    masonry::{core::PointerType, imaging::Painter, properties::AutoHideScrollBar},
    view::{canvas, text_input},
};

use crate::{
    app::{
        tablet::{Calibration, Curve, Response, TouchMode},
        widgets::{PointerAreaAction, PointerAreaView},
    },
    brush::{Brush as BrushSettings, Tip},
    workspace::Request,
};

use super::*;

const GOLD: Color = Color::from_rgb8(250, 191, 107);
const GRAPH_INSET: f64 = 12.;
const HANDLE_RADIUS: f64 = 5.;
const HANDLE_HIT_RADIUS: f64 = 14.;

pub(super) fn status(app: &App) -> impl WidgetView<App> + use<> {
    let active = app.pen.source == Some(PointerType::Pen);
    let enabled = app.pen.settings.curve != Response::Fixed;
    let custom_name = app.pen.settings.active_profile.as_deref();
    let (caption, tint) = match (active, enabled, custom_name) {
        (_, false, _) => ("Fixed".to_owned(), GOLD),
        (_, true, Some(name)) => (name.chars().take(12).collect(), accent()),
        (true, true, None) => ("Stylus".to_owned(), accent()),
        (false, true, None) => ("Pen".to_owned(), FG),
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
                    .line_break_mode(LineBreaking::Clip)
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

fn graph_bounds(size: Size) -> Rect {
    size.to_rect().inset(-GRAPH_INSET)
}

fn norm_to_graph(bounds: Rect, x: f64, y: f64) -> Point {
    Point::new(
        bounds.x0 + bounds.width() * x.clamp(0., 1.),
        bounds.y1 - bounds.height() * y.clamp(0., 1.),
    )
}

fn graph_to_percent(bounds: Rect, point: Point) -> (u8, u8) {
    let nx = ((point.x - bounds.x0) / bounds.width().max(1.)).clamp(0., 1.);
    let ny = ((bounds.y1 - point.y) / bounds.height().max(1.)).clamp(0., 1.);
    ((nx * 100.).round() as u8, (ny * 100.).round() as u8)
}

fn hit_control_point(curve: &Curve, bounds: Rect, point: Point) -> Option<usize> {
    let mut best = None;
    let mut best_dist = HANDLE_HIT_RADIUS;
    for (i, pt) in curve.points().iter().enumerate() {
        let pos = norm_to_graph(bounds, f64::from(pt.x) / 100., f64::from(pt.y) / 100.);
        let dist = pos.distance(point);
        if dist <= best_dist {
            best_dist = dist;
            best = Some(i);
        }
    }
    best
}

fn handle_curve_pointer(app: &mut App, action: PointerAreaAction) {
    use PointerAreaAction::*;
    let size = app.pen.curve_size;
    if size.width <= GRAPH_INSET * 2. || size.height <= GRAPH_INSET * 2. {
        return;
    }
    let bounds = graph_bounds(size);
    match action {
        Pressed { point, .. } | TouchPressed { point, .. } => {
            let mut curve = app.pen.draft.curve.to_curve();
            if let Some(index) = hit_control_point(&curve, bounds, point) {
                app.pen.draft.curve = Response::Custom(curve);
                app.pen.dragging_point = Some(index);
                app.notice.clear();
            } else {
                let (x, y) = graph_to_percent(bounds, point);
                if let Some(index) = curve.add_point(x, y) {
                    app.pen.draft.curve = Response::Custom(curve);
                    app.pen.dragging_point = Some(index);
                    app.notice.clear();
                }
            }
        }
        Moved { point, .. } => {
            if let Some(index) = app.pen.dragging_point {
                let (x, y) = graph_to_percent(bounds, point);
                let mut curve = app.pen.draft.curve.to_curve();
                curve.move_point(index, x, y);
                app.pen.draft.curve = Response::Custom(curve);
            }
        }
        SampleInk { point } => {
            let mut curve = app.pen.draft.curve.to_curve();
            if let Some(index) = hit_control_point(&curve, bounds, point)
                && curve.remove_point(index)
            {
                app.pen.draft.curve = Response::Custom(curve);
                app.pen.dragging_point = None;
                app.notice.clear();
            }
        }
        Released { .. } | Cancelled => {
            app.pen.dragging_point = None;
        }
        _ => {}
    }
}

fn curve_editor(app: &App, height: f64) -> impl WidgetView<App> + use<> {
    let tint = accent();
    let grid = hairline().with_alpha(0.55);
    let bg = recessed_bg();
    let is_custom = matches!(app.pen.draft.curve, Response::Custom(_));
    let point_count = app.pen.draft.curve.to_curve().points().len();
    flex_col((
        flex_row((
            label("Pressure curve").text_size(12.5).color(FG),
            label(format!("{point_count} pts"))
                .text_size(11.)
                .color(MUTED),
            FlexSpacer::Flex(1.),
            is_custom.then(|| {
                button(label("Reset").text_size(11.).color(MUTED), |a: &mut App| {
                    a.pen.draft.select_builtin(Response::Linear);
                    a.pen.dragging_point = None;
                    a.notice.clear();
                })
                .height(20.px())
                .padding(Padding::from_vh(1.px(), 6.px()))
                .corner_radius(4.px())
                .border_width(0.px())
            }),
        ))
        .gap(6.px()),
        sized_box(resize_observer(
            |a: &mut App, size| a.pen.curve_size = size,
            zstack((
                canvas(move |a: &mut App, _, scene, size| {
                    let mut painter = Painter::new(scene);
                    painter.fill_rect(size.to_rect(), bg);
                    let bounds = graph_bounds(size);
                    for p in [0., 0.25, 0.5, 0.75, 1.] {
                        for line in [
                            Line::new(norm_to_graph(bounds, 0., p), norm_to_graph(bounds, 1., p)),
                            Line::new(norm_to_graph(bounds, p, 0.), norm_to_graph(bounds, p, 1.)),
                        ] {
                            painter.stroke(line, &Stroke::new(1.), grid).draw();
                        }
                    }
                    painter
                        .stroke(
                            Line::new(norm_to_graph(bounds, 0., 0.), norm_to_graph(bounds, 1., 1.)),
                            &Stroke::new(1.),
                            MUTED.with_alpha(0.32),
                        )
                        .draw();
                    let response = a.pen.draft.curve;
                    let mut line_path = BezPath::new();
                    let mut fill_path = BezPath::new();
                    let start = norm_to_graph(bounds, 0., response.map(0.));
                    line_path.move_to(start);
                    fill_path.move_to(norm_to_graph(bounds, 0., 0.));
                    fill_path.line_to(start);
                    for n in 1..=100 {
                        let p = f64::from(n) / 100.;
                        let pt = norm_to_graph(bounds, p, response.map(p));
                        line_path.line_to(pt);
                        fill_path.line_to(pt);
                    }
                    fill_path.line_to(norm_to_graph(bounds, 1., 0.));
                    fill_path.close_path();
                    painter.fill(&fill_path, tint.with_alpha(0.11)).draw();
                    painter.stroke(&line_path, &Stroke::new(2.2), tint).draw();

                    // Live pen pressure indicator along the curve.
                    let input = a.brushes.test_pad.pressure;
                    if input > 0. {
                        let out = response.map(input);
                        let live = norm_to_graph(bounds, input, out);
                        painter
                            .stroke(
                                Line::new(norm_to_graph(bounds, input, 0.), live),
                                &Stroke::new(1.),
                                GOLD.with_alpha(0.45),
                            )
                            .draw();
                        painter.fill(Circle::new(live, 4.), GOLD).draw();
                    }

                    // Draggable control points.
                    let editable = response.to_curve();
                    let dragging = a.pen.dragging_point;
                    for (i, pt) in editable.points().iter().enumerate() {
                        let pos =
                            norm_to_graph(bounds, f64::from(pt.x) / 100., f64::from(pt.y) / 100.);
                        let active = dragging == Some(i);
                        let r = if active {
                            HANDLE_RADIUS + 1.5
                        } else {
                            HANDLE_RADIUS
                        };
                        painter
                            .fill(Circle::new(pos, r), if active { tint } else { bg })
                            .draw();
                        painter
                            .stroke(
                                Circle::new(pos, r),
                                &Stroke::new(if active { 2.2 } else { 1.8 }),
                                if active { FG } else { tint },
                            )
                            .draw();
                    }
                })
                .alt_text("Interactive pressure response curve"),
                PointerAreaView::new(handle_curve_pointer).secondary_click(),
            )),
        ))
        .height(height.px())
        .border(hairline(), 1.px())
        .corner_radius(7.px()),
        label("Drag points · Click curve to add · Right-click to remove")
            .text_size(11.)
            .color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(5.px())
}

fn stroke_traces(height: f64) -> impl WidgetView<App> + use<> {
    let grid = hairline().with_alpha(0.5);
    let bg = recessed_bg();
    flex_col((
        label("Recent pen strokes").text_size(11.5).color(MUTED),
        sized_box(
            canvas(move |app: &mut App, _, scene, size| {
                let mut painter = Painter::new(scene);
                painter.fill_rect(size.to_rect(), bg);
                let bounds = size.to_rect().inset(-7.);
                for p in [0.25, 0.5, 0.75] {
                    painter
                        .stroke(
                            Line::new(norm_to_graph(bounds, 0., p), norm_to_graph(bounds, 1., p)),
                            &Stroke::new(1.),
                            grid,
                        )
                        .draw();
                }
                let history = &app.brushes.test_pad.calibration;
                let count = history.traces().count().max(1) as f64;
                let stroke = Stroke::new(1.7);
                for (i, samples) in history.traces().enumerate() {
                    let span = samples.len().saturating_sub(1).max(1) as f64;
                    let mut path = BezPath::new();
                    for (j, &sample) in samples.iter().enumerate() {
                        let x = (i as f64 + (j as f64 / span) * 0.96) / count;
                        let point = norm_to_graph(bounds, x, f64::from(sample) / 100.);
                        if j == 0 {
                            path.move_to(point);
                        } else {
                            path.line_to(point);
                        }
                    }
                    painter.stroke(path, &stroke, GOLD).draw();
                }
            })
            .alt_text("Pen pressure · Last 3 strokes"),
        )
        .height(height.px())
        .border(hairline(), 1.px())
        .corner_radius(7.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(4.px())
}

fn pill(
    text: String,
    active: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text)
            .text_size(12.)
            .color(if active { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        click,
    )
    .height(26.px())
    .padding(Padding::from_vh(3.px(), 8.px()))
    .background_color(if active { selected_bg() } else { recessed_bg() })
    .border(if active { accent() } else { hairline() }, 1.px())
    .corner_radius(6.px())
}

fn profiles_section(app: &App, compact: bool) -> impl WidgetView<App> + use<> {
    let current = app.pen.draft.curve;
    let active_custom = app.pen.draft.active_profile.as_deref();

    let builtins = [
        ("Soft", Response::Soft),
        ("Linear", Response::Linear),
        ("Firm", Response::Firm),
        ("Fixed", Response::Fixed),
    ]
    .into_iter()
    .map(|(name, curve)| {
        let selected = active_custom.is_none() && current == curve;
        pill(name.into(), selected, move |a| {
            a.pen.draft.select_builtin(curve);
            a.pen.dragging_point = None;
            a.pen.profile_name.clear();
            a.notice.clear();
        })
        .flex(1.)
    })
    .collect::<Vec<_>>();

    let custom_chips = (!app.pen.draft.profiles.is_empty()).then(|| {
        let chips = app
            .pen
            .draft
            .profiles
            .iter()
            .map(|profile| {
                let name = profile.name.clone();
                let selected = active_custom == Some(profile.name.as_str());
                let select_name = name.clone();
                pill(name, selected, move |a| {
                    a.pen.draft.select_profile(&select_name);
                    a.pen.dragging_point = None;
                    a.pen.profile_name = select_name.clone();
                    a.notice.clear();
                })
            })
            .collect::<Vec<_>>();
        sized_box(
            portal(flex_row(chips).gap(5.px()))
                .constrain_vertical(true)
                .prop(AutoHideScrollBar(true)),
        )
        .height(30.px())
    });

    let can_delete = active_custom.is_some();
    let delete_target = app.pen.draft.active_profile.clone();
    let save_row = (!compact).then(|| {
        flex_row((
            text_input(app.pen.profile_name.clone(), |a: &mut App, s| {
                a.pen.profile_name = s;
            })
            .placeholder("Name this curve…")
            .text_size(12.)
            .flex(1.),
            button(label("Save").text_size(12.).color(BASE), |a: &mut App| {
                let name = a.pen.profile_name.clone();
                match a.pen.draft.save_profile(&name) {
                    Ok(saved) => {
                        a.pen.profile_name = saved.clone();
                        a.notice = format!("Saved profile \"{saved}\". Apply to keep it.");
                    }
                    Err(msg) => a.notice = msg.into(),
                }
            })
            .height(28.px())
            .padding(Padding::from_vh(3.px(), 10.px()))
            .background_color(accent())
            .border_width(0.px())
            .corner_radius(6.px()),
            can_delete.then(move || {
                let name = delete_target.unwrap_or_default();
                button(
                    label("Delete").text_size(11.5).color(MUTED),
                    move |a: &mut App| {
                        a.pen.draft.delete_profile(&name);
                        a.pen.profile_name.clear();
                        a.notice = format!("Removed profile \"{name}\".");
                    },
                )
                .height(28.px())
                .padding(Padding::from_vh(3.px(), 8.px()))
                .background_color(recessed_bg())
                .border(hairline(), 1.px())
                .corner_radius(6.px())
            }),
        ))
        .gap(5.px())
    });

    flex_col((
        label("Pressure profiles").text_size(12.5).color(FG),
        flex_row(builtins).gap(5.px()),
        custom_chips,
        save_row,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(6.px())
}

fn touch(app: &App) -> impl WidgetView<App> + use<> {
    let settings = &app.pen.draft;
    let modes = [
        ("Navigate", TouchMode::Navigate),
        ("Draw", TouchMode::Draw),
        ("As pen", TouchMode::AsPen),
        ("Ignore", TouchMode::Ignore),
    ]
    .into_iter()
    .map(|(name, mode)| {
        pill(name.into(), settings.touch == mode, move |a| {
            a.pen.draft.touch = mode
        })
        .flex(1.)
    })
    .collect::<Vec<_>>();
    flex_row((
        label("Touch").text_size(12.).color(MUTED),
        modes,
        pill("Rotate".into(), settings.rotate, |a| {
            a.pen.draft.rotate = !a.pen.draft.rotate
        }),
    ))
    .gap(5.px())
}

fn calibrate(a: &mut App) {
    if let Some(curve) = a.brushes.test_pad.calibration.suggestion() {
        a.pen.draft.curve = Response::Custom(curve);
        a.pen.draft.active_profile = None;
        a.notice = "Fitted to your strokes. Adjust points or name & save this profile.".into();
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

    let wide = app.viewport.width >= 820. && app.viewport.height >= 620.;
    let width = if wide {
        (app.viewport.width - 48.).clamp(780., 960.)
    } else {
        (app.viewport.width - 28.).clamp(488., 740.)
    };
    let extra = (app.viewport.height - 560.).clamp(0., 300.);

    let hint = if !app.notice.is_empty() {
        app.notice.as_str()
    } else if app.pen.source == Some(PointerType::Mouse) {
        "Mouse previews ink only. Use a stylus to auto-fit your curve."
    } else if app.pen.source == Some(PointerType::Touch) && app.pen.draft.touch != TouchMode::AsPen
    {
        "Pen reported as touch? Choose As pen below and test again."
    } else if count == Calibration::STROKES {
        "Ready — click Fit curve to match your hand, or drag points directly."
    } else if matches!(curve, Response::Fixed) {
        "Fixed sends 100% pressure. Pick Linear or drag the curve to restore variation."
    } else {
        "Sketch freely here to test feel, or draw 3 varied strokes to auto-fit."
    };

    let pad_toolbar = flex_row((
        label(format!("{count} / {} strokes", Calibration::STROKES))
            .text_size(12.)
            .color(MUTED),
        label(format!(
            "In {:.0}% → Out {:.0}%",
            pressure * 100.,
            curve.map(pressure) * 100.
        ))
        .text_size(12.)
        .color(accent()),
        FlexSpacer::Flex(1.),
        control("Clear", false, |a| {
            a.brushes.test_pad.clear();
            a.notice.clear();
        }),
        action(
            "Fit curve",
            if count == Calibration::STROKES {
                accent()
            } else {
                raised_bg()
            },
            count == Calibration::STROKES,
            count < Calibration::STROKES,
            calibrate,
        ),
    ))
    .gap(8.px());

    let main_area = if wide {
        let curve_h = 176. + extra * 0.22;
        let trace_h = 64. + extra * 0.08;
        let pad_h = (300. + extra * 0.48).min(430.);
        let left = sized_box(
            flex_col((
                profiles_section(app, false),
                curve_editor(app, curve_h),
                stroke_traces(trace_h),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(10.px()),
        )
        .width(336.px());
        let right = flex_col((
            flex_row((
                label("Test pad").text_size(13.).color(FG),
                FlexSpacer::Flex(1.),
                label(hint.to_owned())
                    .text_size(11.5)
                    .color(MUTED)
                    .line_break_mode(LineBreaking::Clip),
            ))
            .gap(8.px()),
            try_brush::drawing_pad(
                BrushSettings::default().preset(Tip::Nib),
                pad_h,
                count == 0 && pressure == 0.,
                app.pen.draft.touch,
            ),
            pad_toolbar,
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(8.px())
        .flex(1.);
        flex_row((left, right))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(16.px())
            .boxed()
    } else {
        let graph_h = 104. + extra * 0.2;
        let pad_h = 106. + extra * 0.3;
        flex_col((
            profiles_section(app, app.viewport.height < 600.),
            flex_row((
                curve_editor(app, graph_h).flex(1.),
                stroke_traces(graph_h).flex(1.),
            ))
            .gap(10.px()),
            try_brush::drawing_pad(
                BrushSettings::default().preset(Tip::Nib),
                pad_h,
                count == 0 && pressure == 0.,
                app.pen.draft.touch,
            ),
            pad_toolbar,
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(8.px())
        .boxed()
    };

    modal(
        width,
        Dim::MaxContent,
        flex_col((
            flex_row((
                label("Pen & touch").text_size(18.).color(FG),
                FlexSpacer::Flex(1.),
                label(format!("Input · {source}"))
                    .text_size(11.5)
                    .color(MUTED)
                    .padding(Padding::from_vh(3.px(), 8.px()))
                    .background_color(recessed_bg())
                    .border(hairline(), 1.px())
                    .corner_radius(5.px()),
            )),
            main_area,
            sized_box(label(""))
                .height(1.px())
                .background_color(hairline()),
            touch(app),
            flex_row((
                label(match app.pen.draft.touch {
                    TouchMode::Navigate => "One finger pans · Pinch with two fingers to zoom.",
                    TouchMode::Draw => "One finger draws · Two fingers move the view.",
                    TouchMode::AsPen => "Treat touch as a pen · Finger gestures disabled.",
                    TouchMode::Ignore => "Canvas ignores touch contacts.",
                })
                .text_size(11.5)
                .color(MUTED),
                FlexSpacer::Flex(1.),
                control("Cancel", false, cancel),
                control("Apply", true, apply),
            ))
            .gap(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}
