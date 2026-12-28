//! Unified bottom-center floating action bar inside the canvas stack.
//! Unmounted while idle; active modes (Transform, Liquify, Selection) populate
//! the same floating bar without ever shifting canvas geometry.

use xilem::{
    AnyWidgetView, Color, WidgetView,
    masonry::{
        layout::{AsUnit, Dim, UnitPoint},
        properties::{BoxShadow, LineBreaking, Padding},
    },
    style::Style,
    view::{button, flex_row, label, sized_box},
};

use crate::config::Command::{Brush, Clear, Deselect, Transform};
use crate::editor::{LiquifyMode, Tool, TransformMode};

use super::super::{App, FG, accent, floating_bg, hairline, hinted, selected_bg};
use super::locked;

const DIVIDER: Color = Color::from_rgba8(255, 255, 255, 22);
const KEY_MUTED: Color = Color::from_rgba8(146, 157, 174, 185);
const TRANSPARENT: Color = Color::from_rgba8(0, 0, 0, 0);

fn strip_shadow() -> BoxShadow {
    BoxShadow {
        blur_radius: 12.px(),
        ..BoxShadow::new(Color::from_rgba8(0, 0, 0, 88), (0., 4.))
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
    .height(24.px())
    .padding(Padding::from_vh(2.px(), 8.px()))
    .background_color(if accented { selected_bg() } else { TRANSPARENT })
    .border_width(0.px())
    .corner_radius(5.px())
}

fn mount_bar(strip: impl WidgetView<App>) -> (Box<AnyWidgetView<App>>, UnitPoint) {
    (
        sized_box(
            sized_box(strip)
                .padding(Padding::from_vh(3.px(), 5.px()))
                .background_color(floating_bg())
                .border(hairline(), 1.px())
                .corner_radius(8.px())
                .box_shadow(strip_shadow()),
        )
        .dims((Dim::MaxContent, Dim::MaxContent))
        .padding(12.px())
        .boxed(),
        UnitPoint::BOTTOM,
    )
}

pub(super) fn bar(app: &App) -> Option<(Box<AnyWidgetView<App>>, UnitPoint)> {
    let editor = app.active_editor();
    if app.viewport.focus_mode || locked(app) || editor.busy() {
        return None;
    }
    let session = &editor.session;
    if session.finish_draft().is_some() {
        return None;
    }
    let compact = app.viewport.narrow;

    if let Some(floating) = session.floating() {
        let modified = !floating.unchanged();
        let moving = floating.mode == TransformMode::Move;
        let strip = flex_row((
            moving.then(|| {
                hinted(
                    action("Transform", if compact { "" } else { "T" }, false, |a| {
                        a.dispatch(Transform);
                    }),
                    "Show transform handles",
                    "T or Ctrl+T · Scale, stretch or rotate selection",
                )
            }),
            moving.then(sep),
            hinted(
                action(
                    "Flip H",
                    if compact { "" } else { "H" },
                    floating.flip_x,
                    |a| a.drawing_editor().session.flip_floating(true),
                ),
                "Flip horizontally",
                "H · Mirror selected pixels left to right",
            ),
            hinted(
                action(
                    "Flip V",
                    if compact { "" } else { "V" },
                    floating.flip_y,
                    |a| a.drawing_editor().session.flip_floating(false),
                ),
                "Flip vertically",
                "V · Mirror selected pixels top to bottom",
            ),
            modified.then(sep),
            modified.then(|| {
                hinted(
                    action("Reset", if compact { "" } else { "R" }, false, |a| {
                        a.drawing_editor().session.reset_floating();
                    }),
                    "Reset transform",
                    "R · Restore original position, scale and rotation",
                )
            }),
            sep(),
            hinted(
                action("Cancel", if compact { "" } else { "Q" }, false, |a| {
                    a.drawing_editor().session.cancel_transform();
                }),
                "Cancel transform",
                "Q, X or Esc · Restore original pixels and selection",
            ),
            hinted(
                action("Apply", if compact { "" } else { "A" }, true, |a| {
                    if let Err(error) = a.drawing_editor().commit_transform() {
                        a.notice = error.into();
                    }
                }),
                "Apply transform",
                "A, Enter, click outside or switch tool · Commit pixels",
            ),
        ))
        .gap(2.px());
        return Some(mount_bar(strip));
    }

    if let Some(liquify) = session.liquify_draft() {
        let modified = liquify.is_modified();
        let mode_btn = |mode: LiquifyMode, key: &'static str, tip: &'static str| {
            hinted(
                action(
                    mode.label(),
                    if compact { "" } else { key },
                    liquify.mode == mode,
                    move |a| {
                        let s = &mut a.drawing_editor().session;
                        if let Some(d) = s.liquify_draft_mut() {
                            d.mode = mode;
                            s.tool_prefs.liquify.mode = mode;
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
                        a.drawing_editor().session.reset_liquify();
                    }),
                    "Reset liquify",
                    "R · Restore all warped layers to original",
                )
            }),
            sep(),
            hinted(
                action("Cancel", if compact { "" } else { "Q" }, false, |a| {
                    a.drawing_editor().session.cancel_liquify();
                }),
                "Cancel liquify",
                "Q or Esc · Discard warp and restore original pixels",
            ),
            hinted(
                action("Apply", if compact { "" } else { "A" }, true, |a| {
                    a.drawing_editor().session.commit_liquify();
                }),
                "Apply liquify",
                "A or Enter · Commit multi-layer warp as one undo step",
            ),
        ))
        .gap(2.px());
        return Some(mount_bar(strip));
    }

    session.selection.as_ref()?;
    let selecting = matches!(editor.tool(), Tool::Select | Tool::Lasso);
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
                "B · Switch to Brush clipped inside this mask",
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
            "D, Esc, Ctrl+D or click outside · Remove active selection mask",
        ),
    ))
    .gap(2.px());
    Some(mount_bar(strip))
}
