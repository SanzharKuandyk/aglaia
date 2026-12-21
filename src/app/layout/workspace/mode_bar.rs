//! Lightweight floating top-center action strips inside the canvas stack for
//! Liquify mode selection and active-mask reminders while painting.
//! Transform and Select/Lasso controls live directly in the reserved top context
//! strip so entering or leaving a mode never shifts canvas geometry.

use xilem::{
    AnyWidgetView, Color, WidgetView,
    masonry::{
        layout::{AsUnit, Dim, UnitPoint},
        properties::{BoxShadow, LineBreaking, Padding},
    },
    style::Style,
    view::{button, flex_row, label, sized_box},
};

use crate::config::Command::{Clear, Deselect, Transform};
use crate::editor::{LiquifyMode, Tool};

use super::super::{App, FG, accent, floating_bg, hairline, hinted, selected_bg};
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
                action("Cancel", if compact { "" } else { "Q" }, false, |a| {
                    a.editor.session.cancel_liquify();
                }),
                "Cancel liquify",
                "Q or Esc · Discard warp and restore original pixels",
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
                .padding(8.px())
                .boxed(),
            UnitPoint::TOP,
        ));
    }

    // While Select/Lasso is active, selection controls live directly in the top
    // context bar. Show a compact top reminder pill only when another tool
    // (such as Brush or Fill) is painting inside an active selection mask.
    session.selection.as_ref()?;
    if matches!(app.editor.tool(), Tool::Select | Tool::Lasso) {
        return None;
    }
    let compact = app.viewport.narrow;
    let key = |cmd| match app.shortcuts.map.binding(cmd).chord.as_str() {
        "Backspace" => "Bksp".to_owned(),
        "Delete" => "Del".to_owned(),
        other => other.to_owned(),
    };
    let transform_key = if compact {
        String::new()
    } else {
        key(Transform)
    };
    let clear_key = if compact { String::new() } else { key(Clear) };
    let deselect_key = if compact {
        String::new()
    } else {
        key(Deselect)
    };
    let strip = flex_row((
        label("Mask")
            .text_size(11.)
            .color(accent())
            .padding(Padding::from_vh(0.px(), 6.px())),
        sep(),
        hinted(
            action("Transform", transform_key, false, |a| a.dispatch(Transform)),
            "Transform selection",
            "Ctrl+T · Move, stretch, rotate or flip selected pixels",
        ),
        sep(),
        hinted(
            action("Clear", clear_key, false, |a| a.dispatch(Clear)),
            "Clear selected pixels",
            "Backspace · Erase pixels inside selection",
        ),
        sep(),
        hinted(
            action("Deselect", deselect_key, true, |a| a.dispatch(Deselect)),
            "Deselect",
            "Ctrl+D or Esc · Remove active selection mask",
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
            .padding(8.px())
            .boxed(),
        UnitPoint::TOP,
    ))
}
