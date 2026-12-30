//! Top contextual tool bar for the canvas workspace.
//! Shows strictly the active mode's parameters and readouts (never prose hints),
//! sized from explicit width breakpoints so controls stay on one baseline.

use xilem::{
    AnyWidgetView, Color, WidgetView,
    masonry::{
        layout::AsUnit,
        properties::{LineBreaking, Padding},
    },
    style::Style,
    view::{FlexSpacer, button, flex_row, label, sized_box},
};

use crate::config::Command::{
    self, Brushes, Clear, Ellipse, Eraser, FillSource, History, Larger, Lasso, Line, Object,
    PickLayer, Rasterize, Rectangle, Redo, ResetSize, Select, SelectOpaque, Smaller, SmoothPath,
    Straighten, StylePath, ThickenPath, ThinPath, Transform, Undo,
};
use crate::config::TOOL_DIAMETER;
use crate::editor::{
    FillMode, LIQUIFY_DIAMETER_MAX, LIQUIFY_DIAMETER_MIN, LIQUIFY_STRENGTH_MAX,
    LIQUIFY_STRENGTH_MIN, LassoFillMode, LiquifyMode, LiquifyScope, RecordingState, Sampling, Tool,
    TransformMode,
};

use super::{
    App, FG, Icon, MUTED, RAIL_WIDTH, SLIDER_HEIGHT, accent, bar_bg, hairline, hinted, icons,
    locked, panel_bg, raised_bg, recessed_bg, scrub, selected_bg, studio,
};

const STRIP_HEIGHT: f64 = 34.;
const CONTROL_HEIGHT: f64 = SLIDER_HEIGHT;
const SEGMENT_HEIGHT: f64 = 22.;
const ICON_GLYPH_PX: f64 = 17.;

// Space reserved on the right for Undo, Redo, History, gaps, and bar padding.
const RIGHT_CONTROLS_WIDTH: f64 = 124.;

// Responsive width breakpoints for the strip left of the inspector dock.
const WIDTH_WIDE_SLIDERS: f64 = 650.;
const WIDTH_SPACIOUS_STRIP: f64 = 970.;
const WIDTH_SHOW_SMOOTHING: f64 = 800.;
const WIDTH_IMAGE_READOUT: f64 = 560.;
const WIDTH_LIQUIFY_TITLE: f64 = 560.;
const WIDTH_LIQUIFY_TWIRL: f64 = 540.;
const WIDTH_LIQUIFY_SEGMENTS: f64 = 680.;
const WIDTH_LIQUIFY_COUNT: f64 = 840.;
const WIDTH_FILL_LASSO_SEGMENTS: f64 = 540.;
const WIDTH_FILL_LASSO_OPACITY: f64 = 620.;
const WIDTH_FILL_GAP: f64 = 600.;
const WIDTH_FILL_EXPAND: f64 = 690.;
const WIDTH_FILL_TOLERANCE: f64 = 780.;
const WIDTH_FILL_TOLERANCE_FULL_LABEL: f64 = 860.;
const WIDTH_FILL_OPACITY: f64 = 920.;

// Reserved widths for fixed controls beside the scrub sliders.
const RESERVED_SPACIOUS_CONTROLS: f64 = 406.;
const RESERVED_COMPACT_CONTROLS: f64 = 308.;
const MIN_TRACK_COLUMN: f64 = 142.;
const SMOOTHING_MIN_WIDTH: f64 = 208.;
const SMOOTHING_MAX_WIDTH: f64 = 244.;
const MAX_PRIMARY_SLIDER_WIDTH: f64 = 234.;
const COMPACT_SHAPE_SLIDER_WIDTH: f64 = 90.;
const COMPACT_BRUSH_SLIDER_WIDTH: f64 = 104.;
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

fn bar_sep() -> impl WidgetView<App> {
    sized_box(label(""))
        .dims((1.px(), 14.px()))
        .background_color(hairline())
}

fn bar_button(
    text: impl Into<String>,
    active: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text.into())
            .text_size(12.)
            .color(if active { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        move |a: &mut App| {
            if !locked(a) {
                click(a);
            }
        },
    )
    .height(CONTROL_HEIGHT.px())
    .padding(Padding::from_vh(3.px(), 9.px()))
    .background_color(if active { selected_bg() } else { raised_bg() })
    .border(
        if active {
            accent().with_alpha(0.6)
        } else {
            hairline()
        },
        1.px(),
    )
    .corner_radius(6.px())
}

fn bar_cmd(text: impl Into<String>, active: bool, command: Command) -> impl WidgetView<App> {
    bar_button(text, active, move |a| a.dispatch(command))
}

fn segment_button(
    text: impl Into<String>,
    active: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text.into())
            .text_size(12.)
            .color(if active { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        move |a: &mut App| {
            if !locked(a) {
                click(a);
            }
        },
    )
    .height(SEGMENT_HEIGHT.px())
    .padding(Padding::from_vh(2.px(), 8.px()))
    .background_color(if active {
        selected_bg()
    } else {
        Color::TRANSPARENT
    })
    .border(
        if active {
            accent().with_alpha(0.55)
        } else {
            Color::TRANSPARENT
        },
        1.px(),
    )
    .corner_radius(5.px())
}

fn segment_cmd(text: &'static str, active: bool, command: Command) -> impl WidgetView<App> {
    segment_button(text, active, move |a| a.dispatch(command))
}

fn segmented<V: WidgetView<App>>(items: Vec<V>) -> impl WidgetView<App> {
    flex_row(items)
        .gap(2.px())
        .padding(2.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px())
}

fn bar_icon(
    glyph: Icon,
    name: &'static str,
    active: bool,
    enabled: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let color = if !enabled {
        MUTED.with_alpha(0.4)
    } else if active {
        accent()
    } else {
        FG
    };
    let bg = if !enabled {
        panel_bg()
    } else if active {
        selected_bg()
    } else {
        raised_bg()
    };
    let border = if !enabled {
        hairline().with_alpha(0.45)
    } else if active {
        accent().with_alpha(0.6)
    } else {
        hairline()
    };
    button(
        sized_box(icons::tinted(glyph, name, color)).dims(ICON_GLYPH_PX.px()),
        click,
    )
    .disabled(!enabled)
    .dims(CONTROL_HEIGHT.px())
    .padding(4.5.px())
    .background_color(bg)
    .border(border, 1.px())
    .corner_radius(6.px())
}

// The inspector floats on small windows. Size controls from the width
// actually left over, including when a saved layout changes the dock width.
pub(super) fn strip_width(app: &App) -> f64 {
    let training_w = if super::shows_training_panel(app) {
        super::training::shell::PANEL_WIDTH + 1.
    } else {
        0.
    };
    let dock = if super::is_dock_docked(app) {
        f64::from(app.layout_spec().width)
    } else {
        0.
    };
    app.viewport.width - RAIL_WIDTH - dock - training_w
}

fn next_liquify_scope(scope: LiquifyScope) -> LiquifyScope {
    match scope {
        LiquifyScope::Active => LiquifyScope::Clipped,
        LiquifyScope::Clipped => LiquifyScope::Visible,
        LiquifyScope::Visible => LiquifyScope::Active,
    }
}

fn scope_label(scope: LiquifyScope) -> &'static str {
    match scope {
        LiquifyScope::Active => "Active",
        LiquifyScope::Clipped => "Clipped",
        LiquifyScope::Visible => "Visible",
    }
}

fn set_liquify_scope(app: &mut App, scope: LiquifyScope) {
    if let Err(error) = app.drawing_editor().session.set_liquify_scope(scope) {
        app.notice = error.into();
    }
}

fn liquify_controls(app: &App, available: f64) -> Box<AnyWidgetView<App>> {
    let liquify = app
        .active_editor()
        .session
        .liquify_draft()
        .expect("liquify active");
    let count = liquify.target_count();
    let scope = liquify.scope;
    let show_title = available >= WIDTH_LIQUIFY_TITLE;
    let show_segments = available >= WIDTH_LIQUIFY_SEGMENTS;
    let show_count = available >= WIDTH_LIQUIFY_COUNT;
    let show_twirl = liquify.mode == LiquifyMode::Twirl && available >= WIDTH_LIQUIFY_TWIRL;

    let budget = (available - RIGHT_CONTROLS_WIDTH).max(0.);
    let mut fixed = if show_segments { 184. } else { 70. };
    if show_title {
        fixed += 56.;
    }
    if show_count {
        fixed += 62.;
    }
    if show_twirl {
        fixed += 54.;
    }
    fixed += 24.;
    let slider_width = ((budget - fixed) / 2.).clamp(108., 196.);

    let scope_seg = |target: LiquifyScope, text: &'static str, tip: &'static str| {
        hinted(
            segment_button(text, scope == target, move |a| set_liquify_scope(a, target)),
            text,
            tip,
        )
        .boxed()
    };

    flex_row((
        show_title.then(|| label("Liquify").text_size(12.).color(accent())),
        show_title.then(bar_sep),
        show_segments.then(|| {
            segmented(vec![
                scope_seg(
                    LiquifyScope::Active,
                    "Active",
                    "L · Warp active raster layer only",
                ),
                scope_seg(
                    LiquifyScope::Clipped,
                    "Clipped",
                    "L · Warp base layer and all clipped layers together",
                ),
                scope_seg(
                    LiquifyScope::Visible,
                    "Visible",
                    "L · Multi-layer warp across all visible unlocked raster layers",
                ),
            ])
        }),
        (!show_segments).then(|| {
            hinted(
                bar_button(
                    scope_label(scope),
                    scope != LiquifyScope::Active,
                    move |a| {
                        set_liquify_scope(a, next_liquify_scope(scope));
                    },
                ),
                "Liquify scope",
                "L · Click to cycle Active, Clipped, or Visible layers",
            )
        }),
        show_count.then(|| {
            label(if count == 1 {
                "1 layer".into()
            } else {
                format!("{count} layers")
            })
            .text_size(11.5)
            .color(MUTED)
            .line_break_mode(LineBreaking::Clip)
        }),
        show_count.then(bar_sep),
        sized_box(
            scrub(
                "Size",
                liquify.diameter,
                LIQUIFY_DIAMETER_MIN..=LIQUIFY_DIAMETER_MAX,
                " px",
                |a, value| {
                    let s = &mut a.drawing_editor().session;
                    if let Some(d) = s.liquify_draft_mut() {
                        d.set_diameter(value);
                        s.tool_prefs.liquify.diameter = d.diameter;
                    }
                },
            )
            .height(SLIDER_HEIGHT.px()),
        )
        .width(slider_width.px()),
        sized_box(
            scrub(
                "Strength",
                u32::from(liquify.strength),
                u32::from(LIQUIFY_STRENGTH_MIN)..=u32::from(LIQUIFY_STRENGTH_MAX),
                "%",
                |a, value| {
                    let s = &mut a.drawing_editor().session;
                    if let Some(d) = s.liquify_draft_mut() {
                        d.set_strength(value as u8);
                        s.tool_prefs.liquify.strength = d.strength;
                    }
                },
            )
            .height(SLIDER_HEIGHT.px()),
        )
        .width(slider_width.px()),
        show_twirl.then(|| {
            hinted(
                bar_button(
                    if liquify.reverse { "CCW" } else { "CW" },
                    liquify.reverse,
                    |a| {
                        let s = &mut a.drawing_editor().session;
                        if let Some(d) = s.liquify_draft_mut() {
                            d.reverse = !d.reverse;
                            s.tool_prefs.liquify.reverse = d.reverse;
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

fn transform_controls(app: &App) -> Box<AnyWidgetView<App>> {
    let floating = app
        .active_editor()
        .session
        .floating()
        .expect("floating active");
    if floating.mode == TransformMode::Move {
        let offset = floating.offset();
        let dx = offset.x.round() as i32;
        let dy = offset.y.round() as i32;
        let title = if floating.original_selection().is_some() {
            "Move selection"
        } else {
            "Move layer"
        };
        return flex_row((
            label(title).text_size(12.).color(accent()),
            bar_sep(),
            label(format!("{dx:+} px, {dy:+} px"))
                .text_size(12.)
                .color(MUTED),
        ))
        .gap(8.px())
        .boxed();
    }
    let angle = floating.image.placement.angle.to_degrees().round() as i32;
    let sx = (floating.scale_x * 100.).round() as i32;
    let sy = (floating.scale_y * 100.).round() as i32;
    let dims = if sx == sy {
        format!("{sx}%   {angle}°")
    } else {
        format!("{sx}% × {sy}%   {angle}°")
    };
    flex_row((
        label("Transform").text_size(12.).color(accent()),
        bar_sep(),
        label(dims).text_size(12.).color(MUTED),
    ))
    .gap(8.px())
    .boxed()
}

fn image_controls(app: &App, available: f64) -> Box<AnyWidgetView<App>> {
    let editor = app.active_editor();
    let image = editor.session.current_layer().image().expect("image layer");
    let p = image.placement;
    let angle = p.angle.to_degrees().round() as i32;
    let transformed =
        (p.scale - 1.).abs() > IMAGE_IDENTITY_EPSILON || p.angle.abs() > IMAGE_IDENTITY_EPSILON;
    flex_row((
        bar_cmd("Transform", editor.image_focused(), Object),
        (available >= WIDTH_IMAGE_READOUT).then(bar_sep),
        (available >= WIDTH_IMAGE_READOUT).then(|| {
            label(format!("{:.0}%   {angle}°", p.scale * 100.))
                .text_size(12.)
                .color(MUTED)
        }),
        transformed.then(|| {
            bar_button("Reset", false, |a| {
                if let Some(image) = a.active_editor().session.current_layer().image() {
                    let mut next = image.placement;
                    next.scale = 1.;
                    next.angle = 0.;
                    if let Err(error) = a.drawing_editor().session.transform_image(next) {
                        a.notice = error.into();
                    }
                }
            })
        }),
        bar_cmd("Rasterize", false, Rasterize),
    ))
    .gap(8.px())
    .boxed()
}

fn next_lasso_mode(mode: LassoFillMode) -> LassoFillMode {
    match mode {
        LassoFillMode::Paint => LassoFillMode::Gradient,
        LassoFillMode::Gradient => LassoFillMode::Cut,
        LassoFillMode::Cut => LassoFillMode::Paint,
    }
}

fn lasso_mode_label(mode: LassoFillMode) -> &'static str {
    match mode {
        LassoFillMode::Paint => "Paint",
        LassoFillMode::Gradient => "Gradient",
        LassoFillMode::Cut => "Cut",
    }
}

fn fill_controls(app: &App, available: f64) -> Box<AnyWidgetView<App>> {
    let s = &app.active_editor().session;
    let opts = s.fill_options;
    let lasso = opts.mode == FillMode::Lasso;
    let budget = (available - RIGHT_CONTROLS_WIDTH).max(0.);
    let show_lasso_segments = available >= WIDTH_FILL_LASSO_SEGMENTS;
    let show_lasso_opacity =
        lasso && opts.lasso_mode != LassoFillMode::Cut && available >= WIDTH_FILL_LASSO_OPACITY;
    let show_bucket_opacity = !lasso && available >= WIDTH_FILL_OPACITY;
    let opacity_width = if lasso {
        (budget - 404.).clamp(108., 160.)
    } else {
        (budget - 620.).clamp(112., 168.)
    };

    let mode_group = segmented(vec![
        hinted(
            segment_button("Bucket", opts.mode == FillMode::Bucket, |a| {
                a.drawing_editor().session.fill_options.mode = FillMode::Bucket;
            }),
            "Bucket fill",
            "Tap inside an enclosed shape to fill",
        )
        .boxed(),
        hinted(
            segment_button("Enclose", opts.mode == FillMode::Enclose, |a| {
                a.drawing_editor().session.fill_options.mode = FillMode::Enclose;
            }),
            "Enclose & fill",
            "Circle an area to fill closed lineart pockets inside",
        )
        .boxed(),
        hinted(
            segment_button("Lasso fill", lasso, |a| {
                a.drawing_editor().session.fill_options.mode = FillMode::Lasso;
            }),
            "Lasso fill",
            "Draw a freehand shape to fill or cut in one gesture",
        )
        .boxed(),
    ]);

    flex_row((
        mode_group,
        (lasso && show_lasso_segments).then(|| {
            segmented(vec![
                hinted(
                    segment_button("Paint", opts.lasso_mode == LassoFillMode::Paint, |a| {
                        a.drawing_editor().session.fill_options.lasso_mode = LassoFillMode::Paint;
                    }),
                    "Lasso paint",
                    ", G · Fill drawn silhouette with primary color & opacity",
                )
                .boxed(),
                hinted(
                    segment_button(
                        "Gradient",
                        opts.lasso_mode == LassoFillMode::Gradient,
                        |a| {
                            a.drawing_editor().session.fill_options.lasso_mode =
                                LassoFillMode::Gradient;
                        },
                    ),
                    "Directional gradient",
                    ", G · Shade primary → secondary from stroke root to farthest tip",
                )
                .boxed(),
                hinted(
                    segment_button("Cut", opts.lasso_mode == LassoFillMode::Cut, |a| {
                        a.drawing_editor().session.fill_options.lasso_mode = LassoFillMode::Cut;
                    }),
                    "Lasso cut",
                    ", G · Carve drawn silhouette out of the active layer",
                )
                .boxed(),
            ])
        }),
        (lasso && !show_lasso_segments).then(|| {
            let current = opts.lasso_mode;
            hinted(
                bar_button(
                    lasso_mode_label(current),
                    current != LassoFillMode::Paint,
                    move |a| {
                        a.drawing_editor().session.fill_options.lasso_mode =
                            next_lasso_mode(current);
                    },
                ),
                "Lasso fill mode",
                ", G · Click to cycle Paint, Gradient, or Cut",
            )
        }),
        (!lasso).then(|| {
            bar_cmd(
                match s.fill_sampling {
                    Sampling::Current => "Current layer",
                    Sampling::Visible => "Visible layers",
                    Sampling::References => "Reference layers",
                },
                s.fill_sampling != Sampling::Current,
                FillSource,
            )
        }),
        (!lasso && available >= WIDTH_FILL_GAP).then(|| {
            hinted(
                bar_button(format!("Gap {} px", opts.gap), opts.gap > 0, |a| {
                    let s = &mut a.drawing_editor().session;
                    s.fill_options.gap = next_in_cycle(s.fill_options.gap, FILL_GAP_STEPS);
                }),
                "Close gap",
                "Click to cycle gap closure (0–6 px) for broken outlines",
            )
        }),
        (!lasso && available >= WIDTH_FILL_EXPAND).then(|| {
            hinted(
                bar_button(format!("Expand {} px", opts.expand), opts.expand > 0, |a| {
                    let s = &mut a.drawing_editor().session;
                    s.fill_options.expand = (s.fill_options.expand + 1) % (FILL_EXPAND_MAX + 1);
                }),
                "Expand under ink",
                "Click to cycle 0–3 px expansion to prevent white halos",
            )
        }),
        (!lasso && available >= WIDTH_FILL_TOLERANCE).then(|| {
            let caption = if available >= WIDTH_FILL_TOLERANCE_FULL_LABEL {
                "Tolerance"
            } else {
                "Tol"
            };
            hinted(
                bar_button(
                    format!("{caption} {}", opts.tolerance),
                    opts.tolerance > 0,
                    |a| {
                        let s = &mut a.drawing_editor().session;
                        s.fill_options.tolerance =
                            next_in_cycle(s.fill_options.tolerance, FILL_TOLERANCE_STEPS);
                    },
                ),
                "Color tolerance",
                "Click to cycle color match tolerance (0–60)",
            )
        }),
        (show_lasso_opacity || show_bucket_opacity).then(|| {
            sized_box(
                scrub("Opacity", s.brush.opacity as u32, 1..=100, "%", |a, v| {
                    a.drawing_editor().session.brush.opacity = v as u8;
                })
                .disabled(locked(app))
                .height(SLIDER_HEIGHT.px()),
            )
            .width(opacity_width.px())
        }),
    ))
    .gap(6.px())
    .boxed()
}

fn brush_controls(app: &App, available: f64) -> Box<AnyWidgetView<App>> {
    let editor = app.active_editor();
    let s = &editor.session;
    let brush = s.brush;
    let current = app.brushes.shelf.active();
    let tool = editor.tool();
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
    let show_size = !(erasing && s.current_layer().is_vector());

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
                .color(if erasing { accent() } else { FG })
                .line_break_mode(LineBreaking::Clip),
            sized_box(icons::symbol(Icon::Down, "Open brushes", false)).dims(12.px()),
        ))
        .gap(6.px()),
        |a: &mut App| a.dispatch(Brushes),
    )
    .height(CONTROL_HEIGHT.px())
    .padding(Padding::from_vh(2.px(), 8.px()))
    .background_color(if erasing { selected_bg() } else { raised_bg() })
    .border(
        if erasing {
            accent().with_alpha(0.6)
        } else {
            hairline()
        },
        1.px(),
    )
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
            segmented(vec![
                segment_cmd("Line", tool == Tool::Line, Line).boxed(),
                segment_cmd("Rect", tool == Tool::Rectangle, Rectangle).boxed(),
                segment_cmd("Oval", tool == Tool::Ellipse, Ellipse).boxed(),
            ])
        }),
        (!shape && !s.current_layer().is_vector()).then_some(brush_menu),
        (!shape && s.current_layer().is_vector()).then(|| {
            bar_cmd(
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
                        a.drawing_editor().session.set_tool_diameter(v);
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
            let modified = s.tool_diameter() != s.default_tool_diameter(&current.brush);
            hinted(
                bar_icon(Icon::Rotate, caption, modified, true, |a| {
                    a.dispatch(ResetSize)
                }),
                caption,
                detail,
            )
        }),
        (!erasing).then(|| {
            sized_box(
                scrub("Opacity", brush.opacity as u32, 1..=100, "%", |a, v| {
                    a.drawing_editor().session.brush.opacity = v as u8;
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
                        a.drawing_editor().session.brush.smoothing = value as u8;
                    },
                )
                .disabled(locked(app))
                .height(SLIDER_HEIGHT.px()),
            )
            .width(smoothing_width.px())
        }),
    ))
    .gap(if labels { 8.px() } else { 5.px() })
    .boxed()
}

pub(super) fn bar(app: &App) -> impl WidgetView<App> + use<> {
    let editor = app.active_editor();
    let s = &editor.session;
    let available = strip_width(app);
    let tool = editor.tool();
    let has_size = matches!(
        tool,
        Tool::Brush | Tool::Eraser | Tool::Line | Tool::Rectangle | Tool::Ellipse
    );

    let options = if app.layer_ui.picking_layer {
        flex_row((
            label("Click artwork to pick its layer")
                .text_size(12.)
                .color(accent()),
            bar_sep(),
            bar_cmd("Cancel", false, PickLayer),
        ))
        .gap(8.px())
        .boxed()
    } else if s.liquify_draft().is_some() {
        liquify_controls(app, available)
    } else if s.floating().is_some() {
        transform_controls(app)
    } else if s.current_layer().image().is_some()
        && !matches!(tool, Tool::Zoom | Tool::Hand | Tool::Rotate | Tool::Picker)
    {
        image_controls(app, available)
    } else if tool == Tool::Object {
        flex_row((
            s.current_layer().is_raster().then(|| {
                hinted(
                    bar_cmd("Transform layer", false, Transform),
                    "Transform raster layer",
                    "Ctrl+T or drag on canvas · Move, stretch, rotate or flip layer",
                )
            }),
            (!app.viewport.narrow || s.selected_path().is_none())
                .then(|| bar_cmd("Pick layer", false, PickLayer)),
            (!app.viewport.narrow && s.selected_path().is_some())
                .then(|| bar_cmd("Smooth", false, SmoothPath)),
            s.selected_path()
                .is_some()
                .then(|| bar_cmd("−", false, ThinPath)),
            s.selected_path()
                .is_some()
                .then(|| bar_cmd("+", false, ThickenPath)),
            s.selected_path()
                .is_some()
                .then(|| bar_cmd("Apply ink", true, StylePath)),
            s.selected_path()
                .is_some()
                .then(|| bar_cmd("Remove", false, Clear)),
        ))
        .gap(6.px())
        .boxed()
    } else if tool == Tool::Fill {
        fill_controls(app, available)
    } else if has_size {
        brush_controls(app, available)
    } else if matches!(tool, Tool::Select | Tool::Lasso) {
        flex_row((
            segmented(vec![
                segment_cmd("Box", tool == Tool::Select, Select).boxed(),
                segment_cmd("Lasso", tool == Tool::Lasso, Lasso).boxed(),
            ]),
            s.selection
                .is_none()
                .then(|| bar_cmd("Select ink in frame", false, SelectOpaque)),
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
            (tool == Tool::Rotate).then(bar_sep),
            (tool == Tool::Rotate).then(|| bar_cmd("Reset", false, Straighten)),
        ))
        .gap(8.px())
        .boxed()
    };

    flex_row((
        options,
        FlexSpacer::Flex(1.),
        bar_icon(Icon::Undo, "Undo", false, s.can_undo(), |a| {
            a.dispatch(Undo)
        }),
        bar_icon(Icon::Redo, "Redo", false, s.can_redo(), |a| {
            a.dispatch(Redo)
        }),
        bar_icon(
            Icon::History,
            "History",
            s.recording_state() == RecordingState::Recording,
            true,
            |a| a.dispatch(History),
        ),
    ))
    .gap(4.px())
    .padding(Padding::from_vh(3.px(), 8.px()))
    .height(STRIP_HEIGHT.px())
    .background_color(bar_bg())
}
