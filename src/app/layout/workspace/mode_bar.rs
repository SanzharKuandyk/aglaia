//! Slim floating contextual action strip for active Selection and Transform modes.
//!
//! Docked calmly at bottom-center of the canvas so small selections (like an eye
//! or hand) stay completely unobstructed and bottom transform handles never
//! collide with the strip.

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
use crate::editor::{LiquifyMode, Tool};

use super::super::{App, FG, accent, hairline, hinted, selected_bg};
use super::locked;

const STRIP_BG: Color = Color::from_rgba8(18, 22, 30, 236);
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
    key: &'static str,
    accented: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let fg = if accented { accent() } else { FG };
    let key_color = if accented {
        accent().with_alpha(0.72)
    } else {
        KEY_MUTED
    };
    button(
        flex_row((
            label(text)
                .text_size(11.5)
                .color(fg)
                .line_break_mode(LineBreaking::Clip),
            (!key.is_empty()).then(|| {
                label(key)
                    .text_size(10.)
                    .color(key_color)
                    .line_break_mode(LineBreaking::Clip)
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
        .background_color(STRIP_BG)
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
    if let Some(floating) = session.floating() {
        let modified = !floating.unchanged();
        let strip = flex_row((
            hinted(
                action("Apply", "A", true, |a| {
                    if let Err(error) = a.editor.session.commit_transform() {
                        a.notice = error.into();
                    }
                }),
                "Apply transform",
                "A or Enter · Commit transformed pixels to layer",
            ),
            sep(),
            hinted(
                action("Flip H", "", floating.flip_x, |a| {
                    a.editor.session.flip_floating(true);
                }),
                "Flip horizontally",
                "H · Mirror selected pixels left to right",
            ),
            hinted(
                action("Flip V", "", floating.flip_y, |a| {
                    a.editor.session.flip_floating(false);
                }),
                "Flip vertically",
                "V · Mirror selected pixels top to bottom",
            ),
            modified.then(sep),
            modified.then(|| {
                hinted(
                    action("Reset", "R", false, |a| {
                        a.editor.session.reset_floating();
                    }),
                    "Reset transform",
                    "R · Restore original position, scale and rotation",
                )
            }),
            sep(),
            hinted(
                action("Cancel", "Esc", false, |a| {
                    a.editor.session.cancel_transform();
                }),
                "Cancel transform",
                "Esc · Restore original pixels",
            ),
        ))
        .gap(2.px())
        .padding(Padding::from_vh(3.px(), 4.px()))
        .background_color(STRIP_BG)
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
    let strip = flex_row((
        hinted(
            action(
                "Transform",
                if selecting { "T" } else { "Ctrl+T" },
                selecting,
                |a| a.dispatch(Transform),
            ),
            "Transform selection",
            "T, Ctrl+T, or drag inside · Move, stretch, rotate or flip",
        ),
        selecting.then(sep),
        selecting.then(|| {
            hinted(
                action("Paint", "B", false, |a| a.dispatch(Brush)),
                "Paint inside selection",
                "B · Switch to Brush and paint clipped inside this mask",
            )
        }),
        sep(),
        hinted(
            action("Clear", "Bksp", false, |a| a.dispatch(Clear)),
            "Clear selected pixels",
            "Backspace · Erase pixels inside selection",
        ),
        sep(),
        hinted(
            action(
                "Deselect",
                if selecting { "D" } else { "Ctrl+D" },
                !selecting,
                |a| a.dispatch(Deselect),
            ),
            "Deselect",
            "D, Esc or Ctrl+D · Remove active selection mask",
        ),
    ))
    .gap(2.px())
    .padding(Padding::from_vh(3.px(), 4.px()))
    .background_color(STRIP_BG)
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
