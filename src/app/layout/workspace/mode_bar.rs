//! Contextual action strips for selection, liquify and transform modes.
//! Transform has a separate workspace row so its actions stay reachable
//! regardless of the position or size of the transformed artwork.

use xilem::{
    AnyWidgetView, Color, WidgetView,
    masonry::{
        layout::{AsUnit, Dim, UnitPoint},
        properties::{BoxShadow, LineBreaking, Padding},
    },
    style::Style,
    view::{FlexSpacer, button, flex_row, label, sized_box},
};

use crate::config::Command::{Brush, Clear, Deselect, Transform};
use crate::editor::{LiquifyMode, Tool};

use super::super::{App, FG, accent, floating_bg, hairline, hinted, panel_bg, selected_bg};
use super::locked;

const DIVIDER: Color = Color::from_rgba8(255, 255, 255, 22);
const KEY_MUTED: Color = Color::from_rgba8(146, 157, 174, 185);
const TRANSPARENT: Color = Color::from_rgba8(0, 0, 0, 0);

fn strip_shadow() -> BoxShadow {
    BoxShadow {
        blur_radius: 10.px(),
        ..BoxShadow::new(Color::from_rgba8(0, 0, 0, 72), (0., 3.))
    }
}

fn sep() -> impl WidgetView<App> {
    sized_box(label(""))
        .dims((1.px(), 14.px()))
        .background_color(DIVIDER)
}

fn action(
    text: &'static str,
    key: impl Into<String>,
    accented: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let key = key.into();
    let fg = if accented { accent() } else { FG };
    let key_color = if accented { accent() } else { KEY_MUTED };
    let key_bg = if accented {
        accent().with_alpha(0.16)
    } else {
        Color::from_rgba8(255, 255, 255, 15)
    };
    button(
        flex_row((
            label(text)
                .text_size(11.5)
                .color(fg)
                .line_break_mode(LineBreaking::Clip),
            (!key.is_empty()).then(|| {
                sized_box(
                    label(key)
                        .text_size(9.5)
                        .color(key_color)
                        .line_break_mode(LineBreaking::Clip),
                )
                .padding(Padding::from_vh(0.px(), 4.px()))
                .background_color(key_bg)
                .corner_radius(3.px())
            }),
        ))
        .gap(5.px()),
        click,
    )
    .height(22.px())
    .padding(Padding::from_vh(2.px(), 8.px()))
    .background_color(if accented { selected_bg() } else { TRANSPARENT })
    .border_width(0.px())
    .corner_radius(5.px())
}

pub(super) fn bar(app: &App) -> Option<(Box<AnyWidgetView<App>>, UnitPoint)> {
    if app.viewport.focus_mode || locked(app) || app.editor.busy() {
        return None;
    }
    let session = &app.editor.session;
    if session.floating().is_some() {
        return None;
    }
    if let Some(liquify) = session.liquify_draft() {
        let modified = liquify.is_modified();
        let compact = app.viewport.narrow;
        let mode_btn = |mode: LiquifyMode, key: &'static str, tip: &'static str| {
            hinted(
                action(
                    mode.label(),
                    if compact { "" } else { key },
                    liquify.mode == mode,
                    move |a| {
                        if let Some(d) = a.editor.session.liquify_draft_mut() {
                            d.mode = mode;
                        }
                    },
                ),
                mode.label(),
                tip,
            )
        };
        let strip = flex_row((
            mode_btn(
                LiquifyMode::Push,
                "1",
                "1 · Drag pixels smoothly along pen motion",
            ),
            mode_btn(
                LiquifyMode::Pinch,
                "2",
                "2 · Pull pixels inward to slim or tighten",
            ),
            mode_btn(
                LiquifyMode::Expand,
                "3",
                "3 · Puff pixels outward to round or enlarge",
            ),
            mode_btn(LiquifyMode::Twirl, "4", "4 · Swirl pixels clockwise or CCW"),
            mode_btn(
                LiquifyMode::Reconstruct,
                "5",
                "5 · Brush warped pixels back toward original",
            ),
            modified.then(sep),
            modified.then(|| {
                hinted(
                    action("Reset", if compact { "" } else { "R" }, false, |a| {
                        a.editor.session.reset_liquify();
                    }),
                    "Reset liquify",
                    "R · Restore all warped layers to original",
                )
            }),
            sep(),
            hinted(
                action("Cancel", if compact { "" } else { "Esc" }, false, |a| {
                    a.editor.session.cancel_liquify();
                }),
                "Cancel liquify",
                "Esc · Discard warp and restore original pixels",
            ),
            hinted(
                action("Apply", if compact { "" } else { "A" }, true, |a| {
                    a.editor.session.commit_liquify();
                }),
                "Apply liquify",
                "A or Enter · Commit multi-layer warp as one undo step",
            ),
        ))
        .gap(2.px())
        .padding(Padding::from_vh(3.px(), 4.px()))
        .background_color(floating_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px())
        .box_shadow(strip_shadow());
        return Some((
            sized_box(strip)
                .dims((Dim::MaxContent, Dim::MaxContent))
                .padding(10.px())
                .boxed(),
            UnitPoint::BOTTOM,
        ));
    }

    session.selection.as_ref()?;
    let selecting = matches!(app.editor.tool(), Tool::Select | Tool::Lasso);
    let compact = app.viewport.narrow;
    let key = |cmd| match app.shortcuts.map.binding(cmd).chord.as_str() {
        "Backspace" => "Bksp".to_owned(),
        "Delete" => "Del".to_owned(),
        other => other.to_owned(),
    };
    let transform_key = if compact {
        String::new()
    } else if selecting {
        "T".into()
    } else {
        key(Transform)
    };
    let paint_key = if compact { String::new() } else { key(Brush) };
    let clear_key = if compact { String::new() } else { key(Clear) };
    let deselect_key = if compact {
        String::new()
    } else if selecting {
        "D".into()
    } else {
        key(Deselect)
    };
    let strip = flex_row((
        hinted(
            action("Transform", transform_key, selecting, |a| {
                a.dispatch(Transform)
            }),
            "Transform selection",
            "T, Ctrl+T, or drag inside · Move, stretch, rotate or flip",
        ),
        selecting.then(sep),
        selecting.then(|| {
            hinted(
                action("Paint", paint_key, false, |a| a.dispatch(Brush)),
                "Paint inside selection",
                "B · Switch to Brush and paint clipped inside this mask",
            )
        }),
        sep(),
        hinted(
            action("Clear", clear_key, false, |a| a.dispatch(Clear)),
            "Clear selected pixels",
            "Backspace · Erase pixels inside selection",
        ),
        sep(),
        hinted(
            action("Deselect", deselect_key, !selecting, |a| {
                a.dispatch(Deselect)
            }),
            "Deselect",
            "D, Esc or Ctrl+D · Remove active selection mask",
        ),
    ))
    .gap(2.px())
    .padding(Padding::from_vh(3.px(), 4.px()))
    .background_color(floating_bg())
    .border(hairline(), 1.px())
    .corner_radius(7.px())
    .box_shadow(strip_shadow());
    Some((
        sized_box(strip)
            .dims((Dim::MaxContent, Dim::MaxContent))
            .padding(10.px())
            .boxed(),
        UnitPoint::BOTTOM,
    ))
}

/// The transform strip occupies its own workspace row, so panning, zooming
/// and dragging the transform cage cannot obscure or reflow its actions.
pub(super) fn transform_bar(app: &App) -> Option<impl WidgetView<App> + use<>> {
    let floating = app.editor.session.floating()?;
    let compact = app.viewport.narrow;
    let state = match floating.original_selection() {
        Some(selection) if selection.polygon().is_some() => "Lasso mask",
        Some(_) => "Area selection",
        None => "Layer transform",
    };
    let guarded = |a: &App| !locked(a);
    let strip = flex_row((
        label(state).text_size(12.).color(accent()),
        FlexSpacer::Flex(1.),
        hinted(
            action(
                "Flip H",
                if compact { "" } else { "H" },
                floating.flip_x,
                move |a| {
                    if guarded(a) {
                        a.editor.session.flip_floating(true);
                    }
                },
            ),
            "Flip horizontally",
            "H · Mirror selected pixels left to right",
        ),
        hinted(
            action(
                "Flip V",
                if compact { "" } else { "V" },
                floating.flip_y,
                move |a| {
                    if guarded(a) {
                        a.editor.session.flip_floating(false);
                    }
                },
            ),
            "Flip vertically",
            "V · Mirror selected pixels top to bottom",
        ),
        sep(),
        hinted(
            action("Reset", if compact { "" } else { "R" }, false, move |a| {
                if guarded(a) {
                    a.editor.session.reset_floating();
                }
            }),
            "Reset transform",
            "R · Restore original position, scale and rotation",
        ),
        hinted(
            action(
                "Cancel",
                if compact { "" } else { "Esc" },
                false,
                move |a| {
                    if guarded(a) {
                        a.editor.session.cancel_transform();
                    }
                },
            ),
            "Cancel transform",
            "Esc · Restore original pixels and selection",
        ),
        hinted(
            action("Apply", if compact { "" } else { "A" }, true, move |a| {
                if guarded(a)
                    && let Err(error) = a.editor.session.commit_transform()
                {
                    a.notice = error.into();
                }
            }),
            "Apply transform",
            "A or Enter · Commit selected pixels",
        ),
    ))
    .gap(5.px())
    .padding(Padding::from_vh(5.px(), 10.px()))
    .background_color(panel_bg());
    Some(strip)
}
