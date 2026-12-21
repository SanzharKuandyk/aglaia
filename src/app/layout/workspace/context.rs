//! Top contextual tool bar for the canvas workspace.
//! Shows strictly the active mode's parameters and readouts (never prose hints),
//! sized from explicit width breakpoints so controls stay on one baseline.

use xilem::{
    AnyWidgetView, WidgetView,
    masonry::{layout::AsUnit, properties::Padding},
    style::Style,
    view::{FlexSpacer, button, flex_row, label, sized_box},
};

use crate::config::Command::{
    Brush, Brushes, Clear, Deselect, Ellipse, Eraser, FillSource, History, Larger, Lasso, Line,
    Object, PickLayer, Rasterize, Rectangle, Redo, ResetSize, Select, SelectOpaque, Smaller,
    Straighten, StylePath, Transform, Undo,
};
use crate::config::TOOL_DIAMETER;
use crate::editor::{
    FillMode, LIQUIFY_DIAMETER_MAX, LIQUIFY_DIAMETER_MIN, LIQUIFY_STRENGTH_MAX,
    LIQUIFY_STRENGTH_MIN, LiquifyMode, LiquifyScope, RecordingState, Sampling, Tool,
};

use super::{
    App, FG, Icon, MUTED, RAIL_WIDTH, SLIDER_HEIGHT, accent, bar_bg, hairline, hinted, icons,
    locked, panel_bg, raised_bg, scrub, selected_bg, studio, tab,
};

const STRIP_HEIGHT: f64 = 34.;
const HISTORY_BUTTON_PX: f64 = 28.;
const PILL_HEIGHT: f64 = 27.;

// Responsive width breakpoints for the strip left of the inspector dock.
const WIDTH_WIDE_SLIDERS: f64 = 650.;
const WIDTH_SPACIOUS_STRIP: f64 = 970.;
const WIDTH_SHOW_SMOOTHING: f64 = 800.;
const WIDTH_IMAGE_READOUT: f64 = 560.;
const WIDTH_LIQUIFY_SCOPE: f64 = 480.;
const WIDTH_LIQUIFY_SLIDERS: f64 = 620.;
const WIDTH_LIQUIFY_COUNT: f64 = 780.;
const WIDTH_FILL_GAP: f64 = 620.;
const WIDTH_FILL_EXPAND: f64 = 700.;
const WIDTH_FILL_TOLERANCE: f64 = 780.;
const WIDTH_FILL_TOLERANCE_FULL_LABEL: f64 = 880.;

// Reserved widths for fixed controls beside the scrub sliders.
const RESERVED_SPACIOUS_CONTROLS: f64 = 406.;
const RESERVED_COMPACT_CONTROLS: f64 = 308.;
const MIN_TRACK_COLUMN: f64 = 142.;
const SMOOTHING_MIN_WIDTH: f64 = 208.;
const SMOOTHING_MAX_WIDTH: f64 = 244.;
const MAX_PRIMARY_SLIDER_WIDTH: f64 = 234.;
const COMPACT_SHAPE_SLIDER_WIDTH: f64 = 92.;
const COMPACT_BRUSH_SLIDER_WIDTH: f64 = 107.;
const LIQUIFY_SIZE_SLIDER_WIDTH: f64 = 142.;
const LIQUIFY_STRENGTH_SLIDER_WIDTH: f64 = 148.;
const BRUSH_NAME_CHARS_SPACIOUS: usize = 13;
const BRUSH_NAME_CHARS_COMPACT: usize = 8;

const FILL_GAP_STEPS: &[u8] = &[0, 1, 2, 4, 6];
const FILL_EXPAND_MAX: u8 = 3;
const FILL_TOLERANCE_STEPS: &[u8] = &[0, 12, 24, 40, 60];
const IMAGE_IDENTITY_EPSILON: f64 = 1e-3;

fn next_in_cycle(current: u8, steps: &[u8]) -> u8 {
    let pos = steps.iter().position(|&v| v == current);
    match pos {
        Some(i) => steps[(i + 1) % steps.len()],
        None => steps[0],
    }
}

fn history_button(
    glyph: Icon,
    name: &'static str,
    command: crate::config::Command,
    enabled: bool,
) -> impl WidgetView<App> {
    let color = if enabled { FG } else { MUTED.with_alpha(0.45) };
    button(
        sized_box(icons::tinted(glyph, name, color)).dims(18.px()),
        move |a: &mut App| a.dispatch(command),
    )
    .disabled(!enabled)
    .dims(HISTORY_BUTTON_PX.px())
    .padding(5.px())
    .background_color(panel_bg())
    .border_width(0.px())
    .corner_radius(6.px())
}

// The inspector floats on small windows. Size controls from the width
// actually left over, including when a saved layout changes the dock width.
fn strip_width(app: &App) -> f64 {
    let dock = if app.viewport.show_inspector && !app.viewport.compact {
        f64::from(app.layout_spec().width)
    } else {
        0.
    };
    app.viewport.width - RAIL_WIDTH - dock
}

fn pill(text: String, active: bool, click: fn(&mut App)) -> impl WidgetView<App> {
    button(
        label(text)
            .text_size(12.)
            .color(if active { accent() } else { FG }),
        move |a: &mut App| {
            if !locked(a) {
                click(a);
            }
        },
    )
    .background_color(if active { selected_bg() } else { panel_bg() })
    .corner_radius(6.px())
    .height(PILL_HEIGHT.px())
    .padding(Padding::from_vh(4.px(), 8.px()))
    .border_width(0.px())
}

fn liquify_controls(app: &App, available: f64) -> Box<AnyWidgetView<App>> {
    let liquify = app.editor.session.liquify_draft().expect("liquify active");
    let count = liquify.target_count();
    let scope_btn =
        |scope: LiquifyScope, text: &'static str, tip: &'static str, click: fn(&mut App)| {
            hinted(pill(text.into(), liquify.scope == scope, click), text, tip)
        };
    let show_sliders = available >= WIDTH_LIQUIFY_SLIDERS;
    let show_scope = available >= WIDTH_LIQUIFY_SCOPE;
    flex_row((
        label("Liquify").text_size(12.).color(accent()),
        show_scope.then(|| {
            flex_row((
                scope_btn(
                    LiquifyScope::Active,
                    "Active",
                    "L · Warp active raster layer only",
                    |a| {
                        if let Err(error) = a.editor.session.set_liquify_scope(LiquifyScope::Active)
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
        (available >= WIDTH_LIQUIFY_COUNT).then(|| {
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
            .width(LIQUIFY_SIZE_SLIDER_WIDTH.px())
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
            .width(LIQUIFY_STRENGTH_SLIDER_WIDTH.px())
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
}

fn transform_controls(app: &App, available: f64) -> Box<AnyWidgetView<App>> {
    let floating = app.editor.session.floating().expect("floating active");
    let angle = floating.image.placement.angle.to_degrees().round() as i32;
    let sx = (floating.scale_x * 100.).round() as i32;
    let sy = (floating.scale_y * 100.).round() as i32;
    let dims = if sx == sy {
        format!("{sx}%  {angle}°")
    } else {
        format!("{sx}%×{sy}%  {angle}°")
    };
    let show_label = available >= 620.;
    let show_dims = available >= 520.;
    let show_keys = available >= 760.;
    let guarded = |a: &App| !locked(a);
    let action_btn = |text: &'static str,
                      key: &'static str,
                      accented: bool,
                      tip_title: &'static str,
                      tip_detail: &'static str,
                      click: fn(&mut App)| {
        let key_fg = if accented { accent() } else { MUTED };
        let key_bg = if accented {
            accent().with_alpha(0.16)
        } else {
            xilem::Color::from_rgba8(255, 255, 255, 15)
        };
        hinted(
            button(
                flex_row((
                    label(text)
                        .text_size(11.5)
                        .color(if accented { accent() } else { FG }),
                    (show_keys && !key.is_empty()).then(|| {
                        sized_box(label(key).text_size(9.5).color(key_fg))
                            .padding(Padding::from_vh(0.px(), 4.px()))
                            .background_color(key_bg)
                            .corner_radius(3.px())
                    }),
                ))
                .gap(5.px()),
                move |a: &mut App| {
                    if guarded(a) {
                        click(a);
                    }
                },
            )
            .background_color(if accented { selected_bg() } else { panel_bg() })
            .border(
                if accented {
                    accent().with_alpha(0.55)
                } else {
                    hairline()
                },
                1.px(),
            )
            .corner_radius(6.px())
            .height(PILL_HEIGHT.px())
            .padding(Padding::from_vh(3.px(), 8.px())),
            tip_title,
            tip_detail,
        )
    };
    flex_row((
        show_label.then(|| {
            label(
                if floating
                    .original_selection()
                    .is_some_and(|selection| selection.polygon().is_some())
                {
                    "Lasso"
                } else {
                    "Transform"
                },
            )
            .text_size(12.)
            .color(accent())
        }),
        show_dims.then(|| label(dims).text_size(11.5).color(MUTED)),
        action_btn(
            "Flip H",
            "H",
            floating.flip_x,
            "Flip horizontally",
            "H · Mirror selected pixels left to right",
            |a| a.editor.session.flip_floating(true),
        ),
        action_btn(
            "Flip V",
            "V",
            floating.flip_y,
            "Flip vertically",
            "V · Mirror selected pixels top to bottom",
            |a| a.editor.session.flip_floating(false),
        ),
        action_btn(
            "Reset",
            "R",
            false,
            "Reset transform",
            "R · Restore original position, scale and rotation",
            |a| a.editor.session.reset_floating(),
        ),
        action_btn(
            "Cancel",
            "Q",
            false,
            "Cancel transform",
            "Q, X or Esc · Restore original pixels and selection",
            |a| a.editor.session.cancel_transform(),
        ),
        action_btn(
            "Apply",
            "A",
            true,
            "Apply transform",
            "A, Enter, click outside or switch tool · Commit pixels",
            |a| {
                if let Err(error) = a.editor.session.commit_transform() {
                    a.notice = error.into();
                }
            },
        ),
    ))
    .gap(5.px())
    .boxed()
}

fn image_controls(app: &App, available: f64) -> Box<AnyWidgetView<App>> {
    let image = app
        .editor
        .session
        .current_layer()
        .image()
        .expect("image layer");
    let p = image.placement;
    let angle = p.angle.to_degrees().round() as i32;
    let transformed =
        (p.scale - 1.).abs() > IMAGE_IDENTITY_EPSILON || p.angle.abs() > IMAGE_IDENTITY_EPSILON;
    flex_row((
        tab("Transform", app.editor.image_focused(), Object),
        (available >= WIDTH_IMAGE_READOUT).then(|| {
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
            .height(PILL_HEIGHT.px())
            .padding(Padding::from_vh(4.px(), 8.px()))
            .border_width(0.px())
        }),
        tab("Rasterize", false, Rasterize),
    ))
    .gap(10.px())
    .boxed()
}

fn fill_controls(app: &App, available: f64) -> impl WidgetView<App> + use<> {
    let s = &app.editor.session;
    let opts = s.fill_options;
    flex_row((
        hinted(
            pill("Bucket".into(), opts.mode == FillMode::Bucket, |a| {
                a.editor.session.fill_options.mode = FillMode::Bucket;
            }),
            "Bucket fill",
            "Tap inside an enclosed shape to fill",
        ),
        hinted(
            pill("Enclose".into(), opts.mode == FillMode::Enclose, |a| {
                a.editor.session.fill_options.mode = FillMode::Enclose;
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
        (available >= WIDTH_FILL_GAP).then(|| {
            hinted(
                pill(format!("Gap {} px", opts.gap), opts.gap > 0, |a| {
                    let cur = a.editor.session.fill_options.gap;
                    a.editor.session.fill_options.gap = next_in_cycle(cur, FILL_GAP_STEPS);
                }),
                "Close gap",
                "Click to cycle gap closure (0–6 px) for broken outlines",
            )
        }),
        (available >= WIDTH_FILL_EXPAND).then(|| {
            hinted(
                pill(format!("Expand {} px", opts.expand), opts.expand > 0, |a| {
                    a.editor.session.fill_options.expand =
                        (a.editor.session.fill_options.expand + 1) % (FILL_EXPAND_MAX + 1);
                }),
                "Expand under ink",
                "Click to cycle 0–3 px expansion to prevent white halos",
            )
        }),
        (available >= WIDTH_FILL_TOLERANCE).then(|| {
            let caption = if available >= WIDTH_FILL_TOLERANCE_FULL_LABEL {
                "Tolerance"
            } else {
                "Tol"
            };
            hinted(
                pill(
                    format!("{caption} {}", opts.tolerance),
                    opts.tolerance > 0,
                    |a| {
                        let cur = a.editor.session.fill_options.tolerance;
                        a.editor.session.fill_options.tolerance =
                            next_in_cycle(cur, FILL_TOLERANCE_STEPS);
                    },
                ),
                "Color tolerance",
                "Click to cycle color match tolerance (0–60)",
            )
        }),
    ))
    .gap(5.px())
}

fn brush_and_fill_controls(app: &App, available: f64) -> Box<AnyWidgetView<App>> {
    let s = &app.editor.session;
    let brush = s.brush;
    let current = app.brushes.shelf.active();
    let tool = app.editor.tool();
    let labels = available >= WIDTH_WIDE_SLIDERS;
    let spacious = available >= WIDTH_SPACIOUS_STRIP;
    let show_smoothing = tool == Tool::Brush && available >= WIDTH_SHOW_SMOOTHING;
    let controls = if spacious {
        RESERVED_SPACIOUS_CONTROLS
    } else {
        RESERVED_COMPACT_CONTROLS
    };
    let smoothing_width = (available - controls - 2. * MIN_TRACK_COLUMN)
        .clamp(SMOOTHING_MIN_WIDTH, SMOOTHING_MAX_WIDTH);
    let erasing = tool == Tool::Eraser;
    let shape = matches!(tool, Tool::Line | Tool::Rectangle | Tool::Ellipse);
    let size = shape || matches!(tool, Tool::Brush | Tool::Eraser);
    let show_size = size && !(erasing && s.current_layer().is_vector());

    let limit = if spacious {
        BRUSH_NAME_CHARS_SPACIOUS
    } else {
        BRUSH_NAME_CHARS_COMPACT
    };
    let name = if current.name.chars().count() > limit {
        let prefix = current.name.chars().take(limit - 1).collect::<String>();
        format!("{prefix}…")
    } else {
        current.name.clone()
    };
    let brush_menu = button(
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

    let slider_width = if labels {
        let remaining = available - controls - if show_smoothing { smoothing_width } else { 0. };
        (remaining / 2.).min(MAX_PRIMARY_SLIDER_WIDTH)
    } else if shape {
        COMPACT_SHAPE_SLIDER_WIDTH
    } else {
        COMPACT_BRUSH_SLIDER_WIDTH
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
        (size && !shape && !s.current_layer().is_vector()).then_some(brush_menu),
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
                .width(slider_width.px()),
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
                icons::icon(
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
                    a.editor.session.brush.opacity = v as u8;
                })
                .disabled(locked(app))
                .height(SLIDER_HEIGHT.px()),
            )
            .width(slider_width.px())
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
        (tool == Tool::Fill).then(|| fill_controls(app, available)),
    ))
    .gap(if labels { 9.px() } else { 5.px() })
    .boxed()
}

pub(super) fn bar(app: &App) -> impl WidgetView<App> + use<> {
    let s = &app.editor.session;
    let available = strip_width(app);
    let tool = app.editor.tool();
    let has_size = matches!(
        tool,
        Tool::Brush | Tool::Eraser | Tool::Line | Tool::Rectangle | Tool::Ellipse
    );

    let options = if app.layer_ui.picking_layer {
        flex_row((
            label("Click artwork to pick its layer")
                .text_size(12.)
                .color(accent()),
            tab("Cancel", false, PickLayer),
        ))
        .boxed()
    } else if s.liquify_draft().is_some() {
        liquify_controls(app, available)
    } else if s.floating().is_some() {
        transform_controls(app, available)
    } else if s.current_layer().image().is_some()
        && !matches!(tool, Tool::Zoom | Tool::Hand | Tool::Rotate | Tool::Picker)
    {
        image_controls(app, available)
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
    } else if has_size || tool == Tool::Fill {
        brush_and_fill_controls(app, available)
    } else if matches!(tool, Tool::Select | Tool::Lasso) {
        let has_selection = s.selection.is_some();
        flex_row((
            flex_row((
                tab("Box", tool == Tool::Select, Select),
                tab("Lasso", tool == Tool::Lasso, Lasso),
            ))
            .gap(2.px()),
            (!has_selection).then(|| tab("Select ink in frame", false, SelectOpaque)),
            has_selection.then(|| {
                hinted(
                    tab("Transform", true, Transform),
                    "Transform selection",
                    "T, Ctrl+T, or drag inside · Move, stretch, rotate or flip",
                )
            }),
            (has_selection && available >= 520.).then(|| {
                hinted(
                    tab("Paint", false, Brush),
                    "Paint inside selection",
                    "B · Switch to Brush clipped inside this mask",
                )
            }),
            has_selection.then(|| {
                hinted(
                    tab("Clear", false, Clear),
                    "Clear selected pixels",
                    "Backspace · Erase pixels inside selection",
                )
            }),
            has_selection.then(|| {
                hinted(
                    tab("Deselect", false, Deselect),
                    "Deselect",
                    "D, Esc, Ctrl+D or click outside · Remove selection mask",
                )
            }),
        ))
        .gap(6.px())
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
        icons::icon(
            Icon::History,
            "History",
            s.recording_state() == RecordingState::Recording,
            |a| a.dispatch(History),
        ),
    ))
    .gap(4.px())
    .padding(Padding::from_vh(3.px(), 8.px()))
    .height(STRIP_HEIGHT.px())
    .background_color(bar_bg())
}
