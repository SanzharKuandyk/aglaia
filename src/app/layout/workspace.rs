use crate::app::reference;
use crate::config::TOOL_DIAMETER;
use crate::editor::{
    FillMode, LIQUIFY_DIAMETER_MAX, LIQUIFY_DIAMETER_MIN, LIQUIFY_STRENGTH_MAX,
    LIQUIFY_STRENGTH_MIN, LiquifyMode, LiquifyScope, RecordingState, Sampling,
};

use super::*;

mod blend;
pub(super) mod dock;
mod finish;
mod footer;
mod mode_bar;
mod quick_actions;

pub(super) use footer::footer;

const RAIL_WIDTH: f64 = 42.;
const SLIDER_HEIGHT: f64 = 28.;

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let layout = app.layout_spec();
    let dock_width = f64::from(layout.width);
    let visible = app.viewport.show_inspector && !app.viewport.focus_mode;
    let docked = visible && !app.viewport.compact;
    let reference = (app.reference.visible
        && !app.viewport.focus_mode
        && app.reference.image.is_some())
    .then(|| {
        let (size, at) = reference::bounds(app);
        sized_box(reference::card(app))
            .dims((size.width.px(), size.height.px()))
            .padding(8.px())
            .alignment(at)
    });
    let brushes =
        (app.layer_ui.brushes_open && !app.viewport.focus_mode && !locked(app)).then(|| {
            sized_box(studio::grid(app))
                .dims((Dim::MaxContent, Dim::MaxContent))
                .padding(8.px())
                .alignment(if layout.left {
                    UnitPoint::TOP_RIGHT
                } else {
                    UnitPoint::TOP_LEFT
                })
        });
    let rendering = (visible && app.layer_ui.blend_open && !locked(app)).then(|| {
        sized_box(blend::menu(app))
            .dims((Dim::MaxContent, Dim::MaxContent))
            .padding(8.px())
            .alignment(if layout.left {
                UnitPoint::BOTTOM_LEFT
            } else {
                UnitPoint::BOTTOM_RIGHT
            })
    });
    let finishing = (!app.viewport.focus_mode && !locked(app))
        .then(|| finish::panel(app))
        .flatten()
        .map(|panel| {
            sized_box(panel)
                .dims((Dim::MaxContent, Dim::MaxContent))
                .padding(8.px())
                .alignment(if layout.left {
                    UnitPoint::TOP_LEFT
                } else {
                    UnitPoint::TOP_RIGHT
                })
        });
    let mode_bar = mode_bar::bar(app).map(|(card, align)| card.alignment(align));
    let quick_actions = quick_actions::menu(app).map(|(card, offset)| {
        transformed(card)
            .translate(offset)
            .alignment(UnitPoint::TOP_LEFT)
    });
    let center = flex_col((
        (!app.viewport.focus_mode).then(|| context(app)),
        (!app.viewport.focus_mode).then(|| {
            sized_box(label(""))
                .height(1.px())
                .background_color(hairline())
        }),
        zstack((
            CanvasView::content(
                &app.editor,
                app.pen.settings.touch,
                app.display.current,
                Some(app.io.generation),
                app.layer_ui.blend_preview,
                app.layer_ui.value_check,
                app.brushes.size_preview,
            ),
            reference,
            brushes,
            rendering,
            finishing,
            quick_actions,
            mode_bar,
        ))
        .flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px());
    let rail_edge = || {
        sized_box(label(""))
            .width(1.px())
            .background_color(hairline())
    };
    let area = flex_row((
        (!app.viewport.focus_mode && !layout.left).then(|| tools(app)),
        (!app.viewport.focus_mode && !layout.left).then(rail_edge),
        (docked && layout.left).then(|| FlexSpacer::Fixed(dock_width.px())),
        center.flex(1.),
        (docked && !layout.left).then(|| FlexSpacer::Fixed(dock_width.px())),
        (!app.viewport.focus_mode && layout.left).then(rail_edge),
        (!app.viewport.focus_mode && layout.left).then(|| tools(app)),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px());
    let dock = visible.then(|| {
        sized_box(dock::inspector(app, dock_width))
            .width(dock_width.px())
            .alignment(if layout.left {
                UnitPoint::TOP_LEFT
            } else {
                UnitPoint::TOP_RIGHT
            })
    });
    zstack((area, dock))
}

fn divider() -> impl WidgetView<App> {
    sized_box(label(""))
        .height(1.px())
        .background_color(hairline())
}

fn tools(app: &App) -> impl WidgetView<App> + use<> {
    let key = |cmd: Command| app.shortcuts.map.binding(cmd).chord.clone();
    let tool = |cmd: Command, tool, glyph, desc: &'static str| {
        let on = app.editor.tool() == tool
            || (tool == Tool::Line && matches!(app.editor.tool(), Tool::Rectangle | Tool::Ellipse));
        let chord = key(cmd);
        let detail = if chord.is_empty() {
            desc.to_owned()
        } else {
            format!("{chord} · {desc}")
        };
        hinted(
            button(
                sized_box(icons::symbol(glyph, cmd.tool_label(), on)).dims(18.px()),
                move |a: &mut App| a.dispatch(cmd),
            )
            .dims(32.px())
            .padding(7.px())
            .background_color(if on { selected_bg() } else { panel_bg() })
            .border_width(0.px())
            .corner_radius(6.px()),
            cmd.tool_label(),
            detail,
        )
    };
    let swatch = |[r, g, b, _]: [u8; 4], at| {
        sized_box(label(" "))
            .dims(20.px())
            .background_color(Color::from_rgb8(r, g, b))
            .border(BASE, 1.px())
            .corner_radius(5.px())
            .alignment(at)
    };
    let ink = hinted(
        button(
            sized_box(zstack((
                swatch(app.color.secondary, UnitPoint::BOTTOM_RIGHT),
                swatch(app.editor.session.brush.ink, UnitPoint::TOP_LEFT),
            )))
            .dims(32.px()),
            |a: &mut App| a.dispatch(Colors),
        )
        .padding(0.px())
        .border_width(0.px())
        .background_color(panel_bg()),
        "Color mixer",
        format!("{} · Pick shades and light variants", key(Colors)),
    );
    flex_col((
        vec![
            tool(Brush, Tool::Brush, Icon::Brush, "Paint with active brush"),
            tool(
                Eraser,
                Tool::Eraser,
                Icon::Eraser,
                "Erase pixels or vector paths",
            ),
        ],
        divider(),
        tool(Line, Tool::Line, Icon::Line, "Straight lines and shapes"),
        tool(Fill, Tool::Fill, Icon::Fill, "Fill enclosed region"),
        tool(
            Picker,
            Tool::Picker,
            Icon::Picker,
            "Sample color from canvas",
        ),
        tool(Select, Tool::Select, Icon::Select, "Rectangular selection"),
        tool(Lasso, Tool::Lasso, Icon::Lasso, "Freehand selection"),
        tool(
            Object,
            Tool::Object,
            Icon::Object,
            "Move or transform layer, image & paths",
        ),
        divider(),
        tool(Hand, Tool::Hand, Icon::Hand, "Pan across the canvas"),
        tool(Rotate, Tool::Rotate, Icon::Rotate, "Rotate canvas view"),
        divider(),
        hinted(
            icon(
                Icon::Grid,
                "Brush library",
                app.layer_ui.brushes_open,
                |a| a.dispatch(Brushes),
            ),
            "Brush library",
            format!("{} · Browse and switch brushes", key(Brushes)),
        ),
        ink,
        hinted(
            icon(Icon::Swap, "Swap colors", false, |a| a.dispatch(Swap)),
            "Swap colors",
            format!("{} · Switch primary and secondary ink", key(Swap)),
        ),
        FlexSpacer::Flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(if app.viewport.short { 1.px() } else { 4.px() })
    .padding(Padding::from_vh(5.px(), 4.5.px()))
    .width((RAIL_WIDTH - 1.).px())
    .background_color(panel_bg())
}

fn locked(app: &App) -> bool {
    !matches!(app.overlay, Overlay::None) || app.document_pending() || app.editor.busy()
}

fn history_button(
    glyph: Icon,
    name: &'static str,
    command: Command,
    enabled: bool,
) -> impl WidgetView<App> {
    let color = if enabled { FG } else { MUTED.with_alpha(0.45) };
    button(
        sized_box(icons::tinted(glyph, name, color)).dims(18.px()),
        move |a: &mut App| a.dispatch(command),
    )
    .disabled(!enabled)
    .dims(28.px())
    .padding(5.px())
    .background_color(panel_bg())
    .border_width(0.px())
    .corner_radius(6.px())
}

// The inspector floats on small windows. Size the controls from the space
// actually left over, including when a saved layout changes the dock width.
fn strip_width(app: &App) -> f64 {
    let dock = if app.viewport.show_inspector && !app.viewport.compact {
        f64::from(app.layout_spec().width)
    } else {
        0.
    };
    app.viewport.width - RAIL_WIDTH - dock
}

fn context(app: &App) -> impl WidgetView<App> + use<> {
    let s = &app.editor.session;
    let brush = s.brush;
    let current = app.brushes.shelf.active();
    let available = strip_width(app);
    let labels = available >= 650.;
    let spacious = available >= 970.;
    // The longer smoothing label needs a wider column to keep the three
    // rails on one baseline. At compact widths Z still cycles the presets.
    let show_smoothing = app.editor.tool() == Tool::Brush && available >= 800.;
    let controls = if spacious { 406. } else { 308. };
    let min_track_column = 142.;
    let smoothing_width = (available - controls - 2. * min_track_column).clamp(208., 244.);
    let erasing = app.editor.tool() == Tool::Eraser;
    let limit = if spacious { 13 } else { 8 };
    let name = if current.name.chars().count() > limit {
        let prefix = current.name.chars().take(limit - 1).collect::<String>();
        format!("{prefix}…")
    } else {
        current.name.clone()
    };
    let menu = button(
        flex_row((
            (spacious && !erasing)
                .then(|| sized_box(studio::preview(brush)).dims((60.px(), 21.px()))),
            label(if erasing { "Eraser".into() } else { name })
                .text_size(12.)
                .color(if erasing { accent() } else { FG }),
            sized_box(icons::symbol(Icon::Down, "Open brushes", false)).dims(12.px()),
        ))
        .gap(6.px()),
        |a: &mut App| a.dispatch(Brushes),
    )
    .height(26.px())
    .padding(Padding::from_vh(2.px(), 7.px()))
    .background_color(if erasing { selected_bg() } else { raised_bg() })
    .border(hairline(), 1.px())
    .corner_radius(6.px());
    let tool = app.editor.tool();
    let shape = matches!(tool, Tool::Line | Tool::Rectangle | Tool::Ellipse);
    let size = shape || matches!(tool, Tool::Brush | Tool::Eraser);
    let show_size = size && !(erasing && s.current_layer().is_vector());
    let pill = |text: String, active: bool, click: fn(&mut App)| {
        button(
            label(text)
                .text_size(12.)
                .color(if active { accent() } else { FG }),
            move |a: &mut App| {
                if !locked(a) {
                    click(a)
                }
            },
        )
        .background_color(if active { selected_bg() } else { panel_bg() })
        .corner_radius(6.px())
        .height(27.px())
        .padding(Padding::from_vh(4.px(), 8.px()))
        .border_width(0.px())
    };
    let options = if app.layer_ui.picking_layer {
        flex_row((
            label("Click artwork to pick its layer")
                .text_size(12.)
                .color(accent()),
            tab("Cancel", false, PickLayer),
        ))
        .boxed()
    } else if let Some(liquify) = s.liquify_draft() {
        let count = liquify.target_count();
        let scope_btn =
            |scope: LiquifyScope, text: &'static str, tip: &'static str, click: fn(&mut App)| {
                hinted(pill(text.into(), liquify.scope == scope, click), text, tip)
            };
        let show_sliders = available >= 620.;
        let show_scope_group = available >= 480.;
        flex_row((
            label("Liquify").text_size(12.).color(accent()),
            show_scope_group.then(|| {
                flex_row((
                    scope_btn(
                        LiquifyScope::Active,
                        "Active",
                        "L · Warp active raster layer only",
                        |a| {
                            if let Err(error) =
                                a.editor.session.set_liquify_scope(LiquifyScope::Active)
                            {
                                a.notice = error.into();
                            }
                        },
                    ),
                    scope_btn(
                        LiquifyScope::Clipped,
                        "Clipped",
                        "L · Warp base layer and all clipped layers together",
                        |a| {
                            if let Err(error) =
                                a.editor.session.set_liquify_scope(LiquifyScope::Clipped)
                            {
                                a.notice = error.into();
                            }
                        },
                    ),
                    scope_btn(
                        LiquifyScope::Visible,
                        "Visible",
                        "L · Multi-layer warp across all visible unlocked raster layers",
                        |a| {
                            if let Err(error) =
                                a.editor.session.set_liquify_scope(LiquifyScope::Visible)
                            {
                                a.notice = error.into();
                            }
                        },
                    ),
                ))
                .gap(2.px())
            }),
            (available >= 780.).then(|| {
                label(if count == 1 {
                    "1 layer".into()
                } else {
                    format!("{count} layers")
                })
                .text_size(11.5)
                .color(MUTED)
            }),
            show_sliders.then(|| {
                sized_box(
                    scrub(
                        "Size",
                        liquify.diameter,
                        LIQUIFY_DIAMETER_MIN..=LIQUIFY_DIAMETER_MAX,
                        " px",
                        |a, value| {
                            if let Some(d) = a.editor.session.liquify_draft_mut() {
                                d.set_diameter(value);
                            }
                        },
                    )
                    .height(SLIDER_HEIGHT.px()),
                )
                .width(142.px())
            }),
            show_sliders.then(|| {
                sized_box(
                    scrub(
                        "Strength",
                        u32::from(liquify.strength),
                        u32::from(LIQUIFY_STRENGTH_MIN)..=u32::from(LIQUIFY_STRENGTH_MAX),
                        "%",
                        |a, value| {
                            if let Some(d) = a.editor.session.liquify_draft_mut() {
                                d.set_strength(value as u8);
                            }
                        },
                    )
                    .height(SLIDER_HEIGHT.px()),
                )
                .width(148.px())
            }),
            (liquify.mode == LiquifyMode::Twirl).then(|| {
                hinted(
                    pill(
                        if liquify.reverse { "CCW" } else { "CW" }.into(),
                        liquify.reverse,
                        |a| {
                            if let Some(d) = a.editor.session.liquify_draft_mut() {
                                d.reverse = !d.reverse;
                            }
                        },
                    ),
                    "Twirl direction",
                    "Click to switch clockwise / counter-clockwise swirl",
                )
            }),
        ))
        .gap(7.px())
        .boxed()
    } else if let Some(floating) = s.floating() {
        let p = floating.image.placement;
        let angle = p.angle.to_degrees().round() as i32;
        let sx = (floating.scale_x * 100.).round() as i32;
        let sy = (floating.scale_y * 100.).round() as i32;
        let dims = if sx == sy {
            format!("{sx}%   {angle}°")
        } else {
            format!("{sx}% × {sy}%   {angle}°")
        };
        flex_row((
            label("Transform").text_size(12.).color(accent()),
            label(dims).text_size(12.).color(MUTED),
        ))
        .gap(8.px())
        .boxed()
    } else if let Some(image) = s.current_layer().image()
        && !matches!(tool, Tool::Zoom | Tool::Hand | Tool::Rotate | Tool::Picker)
    {
        let p = image.placement;
        let angle = p.angle.to_degrees().round() as i32;
        let transformed = (p.scale - 1.).abs() > 1e-3 || p.angle.abs() > 1e-3;
        flex_row((
            tab("Transform", app.editor.image_focused(), Object),
            (available >= 560.).then(|| {
                label(format!("{:.0}%   {angle}°", p.scale * 100.))
                    .text_size(12.)
                    .color(MUTED)
            }),
            transformed.then(|| {
                button(label("Reset").text_size(12.).color(FG), |a: &mut App| {
                    if !locked(a)
                        && let Some(image) = a.editor.session.current_layer().image()
                    {
                        let mut next = image.placement;
                        next.scale = 1.;
                        next.angle = 0.;
                        if let Err(error) = a.editor.session.transform_image(next) {
                            a.notice = error.into();
                        }
                    }
                })
                .background_color(panel_bg())
                .corner_radius(6.px())
                .height(27.px())
                .padding(Padding::from_vh(4.px(), 8.px()))
                .border_width(0.px())
            }),
            tab("Rasterize", false, Rasterize),
        ))
        .gap(10.px())
        .boxed()
    } else if tool == Tool::Object {
        flex_row((
            s.current_layer().is_raster().then(|| {
                hinted(
                    tab("Transform layer", false, Transform),
                    "Transform raster layer",
                    "Ctrl+T or drag on canvas · Move, stretch, rotate or flip layer",
                )
            }),
            (!app.viewport.narrow || s.selected_path().is_none())
                .then(|| tab("Pick layer", false, PickLayer)),
            s.selected_path()
                .is_some()
                .then(|| tab("Apply ink", true, StylePath)),
            s.selected_path()
                .is_some()
                .then(|| tab("Remove", false, Clear)),
        ))
        .gap(8.px())
        .boxed()
    } else if size || tool == Tool::Fill {
        // Leave room for the tool selector, reset and three history buttons.
        let width = if labels {
            // Reserve space for history and the selected brush. Its sample
            // and longer name are visible only in the spacious strip.
            let remaining =
                available - controls - if show_smoothing { smoothing_width } else { 0. };
            (remaining / 2.).min(234.)
        } else if shape {
            92.
        } else {
            107.
        };
        flex_row((
            shape.then(|| {
                flex_row((
                    tab("Line", tool == Tool::Line, Line),
                    tab("Rect", tool == Tool::Rectangle, Rectangle),
                    tab("Oval", tool == Tool::Ellipse, Ellipse),
                ))
                .gap(1.px())
            }),
            (size && !shape && !s.current_layer().is_vector()).then_some(menu),
            (size && !shape && s.current_layer().is_vector()).then(|| {
                tab(
                    if erasing { "Erase path" } else { "Edit path" },
                    erasing,
                    if erasing { Eraser } else { Object },
                )
            }),
            show_size.then(|| {
                let smaller = &app.shortcuts.map.binding(Smaller).chord;
                let larger = &app.shortcuts.map.binding(Larger).chord;
                let detail = if !smaller.is_empty() && !larger.is_empty() {
                    format!("{smaller} / {larger} · Decrease or increase size")
                } else {
                    "Decrease or increase size".into()
                };
                hinted(
                    sized_box(
                        scrub("Size", s.tool_diameter(), TOOL_DIAMETER, " px", |a, v| {
                            a.editor.session.set_tool_diameter(v);
                            a.brushes.size_preview = true;
                        })
                        .disabled(locked(app))
                        .height(SLIDER_HEIGHT.px()),
                    )
                    .width(width.px()),
                    if erasing { "Eraser size" } else { "Brush size" },
                    detail,
                )
            }),
            show_size.then(|| {
                let caption = if erasing {
                    "Restore eraser size"
                } else {
                    "Restore brush size"
                };
                let reset_chord = &app.shortcuts.map.binding(ResetSize).chord;
                let detail = if reset_chord.is_empty() {
                    "Return to brush default size".into()
                } else {
                    format!("{reset_chord} · Return to brush default size")
                };
                hinted(
                    icon(
                        Icon::Rotate,
                        caption,
                        s.tool_diameter() != s.default_tool_diameter(&current.brush),
                        |a| a.dispatch(ResetSize),
                    ),
                    caption,
                    detail,
                )
            }),
            (!erasing).then(|| {
                sized_box(
                    scrub("Opacity", brush.opacity as u32, 1..=100, "%", |a, v| {
                        a.editor.session.brush.opacity = v as u8
                    })
                    .disabled(locked(app))
                    .height(SLIDER_HEIGHT.px()),
                )
                .width(width.px())
            }),
            show_smoothing.then(|| {
                sized_box(
                    scrub(
                        "Stroke smoothing",
                        brush.smoothing.into(),
                        0..=100,
                        "%",
                        |a, value| {
                            a.editor.session.brush.smoothing = value as u8;
                        },
                    )
                    .disabled(locked(app))
                    .height(SLIDER_HEIGHT.px()),
                )
                .width(smoothing_width.px())
            }),
            (tool == Tool::Fill).then(|| {
                let opts = s.fill_options;
                flex_row((
                    hinted(
                        pill("Bucket".into(), opts.mode == FillMode::Bucket, |a| {
                            a.editor.session.fill_options.mode = FillMode::Bucket
                        }),
                        "Bucket fill",
                        "Tap inside an enclosed shape to fill",
                    ),
                    hinted(
                        pill("Enclose".into(), opts.mode == FillMode::Enclose, |a| {
                            a.editor.session.fill_options.mode = FillMode::Enclose
                        }),
                        "Enclose & fill",
                        "Circle an area to fill closed lineart pockets inside",
                    ),
                    tab(
                        match s.fill_sampling {
                            Sampling::Current => "Current layer",
                            Sampling::Visible => "Visible layers",
                            Sampling::References => "Reference layers",
                        },
                        s.fill_sampling != Sampling::Current,
                        FillSource,
                    ),
                    (available >= 620.).then(|| {
                        hinted(
                            pill(format!("Gap {} px", opts.gap), opts.gap > 0, |a| {
                                a.editor.session.fill_options.gap =
                                    match a.editor.session.fill_options.gap {
                                        0 => 1,
                                        1 => 2,
                                        2 => 4,
                                        4 => 6,
                                        _ => 0,
                                    };
                            }),
                            "Close gap",
                            "Click to cycle gap closure (0–6 px) for broken outlines",
                        )
                    }),
                    (available >= 700.).then(|| {
                        hinted(
                            pill(format!("Expand {} px", opts.expand), opts.expand > 0, |a| {
                                a.editor.session.fill_options.expand =
                                    (a.editor.session.fill_options.expand + 1) % 4;
                            }),
                            "Expand under ink",
                            "Click to cycle 0–3 px expansion to prevent white halos",
                        )
                    }),
                    (available >= 780.).then(|| {
                        hinted(
                            pill(
                                format!(
                                    "{} {}",
                                    if available >= 880. {
                                        "Tolerance"
                                    } else {
                                        "Tol"
                                    },
                                    opts.tolerance
                                ),
                                opts.tolerance > 0,
                                |a| {
                                    a.editor.session.fill_options.tolerance =
                                        match a.editor.session.fill_options.tolerance {
                                            0 => 12,
                                            12 => 24,
                                            24 => 40,
                                            40 => 60,
                                            _ => 0,
                                        };
                                },
                            ),
                            "Color tolerance",
                            "Click to cycle color match tolerance (0–60)",
                        )
                    }),
                ))
                .gap(5.px())
            }),
        ))
        .gap(if labels { 9.px() } else { 5.px() })
        .boxed()
    } else if matches!(tool, Tool::Select | Tool::Lasso) {
        flex_row((
            flex_row((
                tab("Box", tool == Tool::Select, Select),
                tab("Lasso", tool == Tool::Lasso, Lasso),
            ))
            .gap(2.px()),
            s.selection
                .is_none()
                .then(|| tab("Select ink in frame", false, SelectOpaque)),
        ))
        .gap(8.px())
        .boxed()
    } else {
        let title = match tool {
            Tool::Zoom => "Zoom",
            Tool::Hand => "Hand",
            Tool::Rotate => "Rotate",
            _ => "Picker",
        };
        flex_row((
            label(title).text_size(12.).color(MUTED),
            (tool == Tool::Rotate).then(|| tab("Reset", false, Straighten)),
        ))
        .gap(8.px())
        .boxed()
    };
    flex_row((
        options,
        FlexSpacer::Flex(1.),
        history_button(Icon::Undo, "Undo", Undo, s.past().next().is_some()),
        history_button(Icon::Redo, "Redo", Redo, s.future().next().is_some()),
        icon(
            Icon::History,
            "History",
            s.recording_state() == RecordingState::Recording,
            |a| a.dispatch(History),
        ),
    ))
    .gap(4.px())
    .padding(Padding::from_vh(3.px(), 8.px()))
    .height(34.px())
    .background_color(bar_bg())
}
