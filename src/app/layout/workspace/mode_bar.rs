//! Contextual floating action bar anchored near the active Selection or
//! Transform box, displaying mode-scoped hotkeys as keycap badges.

use xilem::{
    AnyWidgetView, Color, WidgetView,
    kurbo::Rect,
    masonry::{
        layout::{AsUnit, Dim, UnitPoint},
        properties::{LineBreaking, Padding},
    },
    style::Style,
    view::{button, flex_row, label, sized_box},
};

use crate::config::Command::{Brush, Clear, Deselect, Transform};
use crate::editor::Tool;

use super::super::{
    App, BASE, FG, MUTED, accent, floating_shadow, hairline, hinted, panel_bg, raised_bg,
    recessed_bg, selected_bg,
};
use super::locked;

const BAR_MARGIN: f64 = 12.;
const BAR_HEIGHT: f64 = 38.;
const GAP_BELOW: f64 = 16.;
const GAP_ABOVE_SELECTION: f64 = 16.;
const GAP_ABOVE_TRANSFORM: f64 = 38.;

pub(super) fn bar(app: &App) -> Option<(Box<AnyWidgetView<App>>, UnitPoint)> {
    if app.viewport.focus_mode || locked(app) || app.editor.busy() {
        return None;
    }
    let session = &app.editor.session;
    if let Some(floating) = session.floating() {
        let modified = !floating.unchanged();
        let screen_rect = (app.editor.canvas.transform() * floating.box_transform())
            .transform_rect_bbox(floating.image.rect());
        let est_width = if modified { 415. } else { 340. };
        let align = anchor_alignment(app, screen_rect, est_width, true);
        let card = flex_row((
            hinted(
                key_pill("A", "Apply", true, false, |a| {
                    if let Err(error) = a.editor.session.commit_transform() {
                        a.notice = error.into();
                    }
                }),
                "Apply transform",
                "A or Enter · Stamp transformed pixels onto layer",
            ),
            hinted(
                key_pill("H", "Flip H", false, floating.flip_x, |a| {
                    a.editor.session.flip_floating(true);
                }),
                "Flip horizontally",
                "H · Mirror selected pixels left to right",
            ),
            hinted(
                key_pill("V", "Flip V", false, floating.flip_y, |a| {
                    a.editor.session.flip_floating(false);
                }),
                "Flip vertically",
                "V · Mirror selected pixels top to bottom",
            ),
            modified.then(|| {
                hinted(
                    key_pill("R", "Reset", false, false, |a| {
                        a.editor.session.reset_floating();
                    }),
                    "Reset transform",
                    "R · Restore original position, scale and rotation",
                )
            }),
            hinted(
                key_pill("Esc", "Cancel", false, false, |a| {
                    a.editor.session.cancel_transform();
                }),
                "Cancel transform",
                "Esc · Restore original pixels",
            ),
        ))
        .gap(5.px())
        .padding(Padding::from_vh(5.px(), 7.px()))
        .background_color(panel_bg())
        .border(hairline(), 1.px())
        .corner_radius(9.px())
        .box_shadow(floating_shadow());
        return Some((
            sized_box(card)
                .dims((Dim::MaxContent, Dim::MaxContent))
                .padding(BAR_MARGIN.px())
                .boxed(),
            align,
        ));
    }

    let selection = session.selection.as_ref()?;
    let selecting = matches!(app.editor.tool(), Tool::Select | Tool::Lasso);
    let screen_rect = app
        .editor
        .canvas
        .transform()
        .transform_rect_bbox(selection.bounds);
    let est_width = if selecting { 355. } else { 295. };
    let align = anchor_alignment(app, screen_rect, est_width, false);
    let card = flex_row((
        hinted(
            key_pill(
                if selecting { "T" } else { "Ctrl+T" },
                "Transform",
                selecting,
                false,
                |a| a.dispatch(Transform),
            ),
            "Transform selection",
            "T, Ctrl+T, or drag inside · Move, stretch, rotate or flip",
        ),
        selecting.then(|| {
            hinted(
                key_pill("B", "Paint", false, false, |a| a.dispatch(Brush)),
                "Paint inside selection",
                "B · Switch to Brush and paint clipped inside this mask",
            )
        }),
        hinted(
            key_pill("Bksp", "Clear", false, false, |a| a.dispatch(Clear)),
            "Clear selected pixels",
            "Backspace · Erase pixels inside selection",
        ),
        hinted(
            key_pill(
                if selecting { "D" } else { "Ctrl+D" },
                "Deselect",
                !selecting,
                false,
                |a| a.dispatch(Deselect),
            ),
            "Deselect",
            "D, Esc or Ctrl+D · Remove active selection mask",
        ),
    ))
    .gap(5.px())
    .padding(Padding::from_vh(5.px(), 7.px()))
    .background_color(panel_bg())
    .border(hairline(), 1.px())
    .corner_radius(9.px())
    .box_shadow(floating_shadow());
    Some((
        sized_box(card)
            .dims((Dim::MaxContent, Dim::MaxContent))
            .padding(BAR_MARGIN.px())
            .boxed(),
        align,
    ))
}

fn anchor_alignment(app: &App, target: Rect, est_width: f64, is_transform: bool) -> UnitPoint {
    let view = app.editor.canvas.viewport.view_rect();
    if view.width() <= 1. || view.height() <= 1. {
        return UnitPoint::BOTTOM;
    }
    let bar_w = est_width.min((view.width() - 2. * BAR_MARGIN).max(1.));
    let free_w = (view.width() - bar_w - 2. * BAR_MARGIN).max(1.);
    let free_h = (view.height() - BAR_HEIGHT - 2. * BAR_MARGIN).max(1.);

    let below_y = target.y1 + GAP_BELOW;
    let above_gap = if is_transform {
        GAP_ABOVE_TRANSFORM
    } else {
        GAP_ABOVE_SELECTION
    };
    let above_y = target.y0 - above_gap - BAR_HEIGHT;

    let visible_x = target.x1 > 0. && target.x0 < view.width();
    let (x, y) =
        if visible_x && below_y >= BAR_MARGIN && below_y + BAR_HEIGHT <= view.height() - BAR_MARGIN
        {
            (target.center().x - bar_w * 0.5, below_y)
        } else if visible_x
            && above_y >= BAR_MARGIN
            && above_y + BAR_HEIGHT <= view.height() - BAR_MARGIN
        {
            (target.center().x - bar_w * 0.5, above_y)
        } else {
            (
                (view.width() - bar_w) * 0.5,
                view.height() - BAR_MARGIN - BAR_HEIGHT,
            )
        };

    let u = ((x - BAR_MARGIN) / free_w).clamp(0., 1.);
    let v = ((y - BAR_MARGIN) / free_h).clamp(0., 1.);
    UnitPoint::new(u, v)
}

fn key_pill(
    key: &'static str,
    text: &'static str,
    primary: bool,
    active: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let badge_bg = if primary {
        Color::from_rgba8(14, 18, 26, 48)
    } else if active {
        selected_bg()
    } else {
        recessed_bg()
    };
    let badge_fg = if primary {
        BASE
    } else if active {
        accent()
    } else {
        MUTED
    };
    let badge_border = if primary {
        Color::from_rgba8(14, 18, 26, 65)
    } else {
        hairline()
    };
    let badge = sized_box(
        label(key)
            .text_size(10.)
            .color(badge_fg)
            .line_break_mode(LineBreaking::Clip),
    )
    .padding(Padding::from_vh(1.px(), 4.px()))
    .background_color(badge_bg)
    .border(badge_border, 1.px())
    .corner_radius(4.px());

    let text_color = if primary {
        BASE
    } else if active {
        accent()
    } else {
        FG
    };
    let border_width = if active && !primary { 1.px() } else { 0.px() };
    button(
        flex_row((
            badge,
            label(text)
                .text_size(11.5)
                .color(text_color)
                .line_break_mode(LineBreaking::Clip),
        ))
        .gap(5.px()),
        click,
    )
    .height(26.px())
    .padding(Padding::from_vh(2.px(), 7.px()))
    .background_color(if primary {
        accent()
    } else if active {
        selected_bg()
    } else {
        raised_bg()
    })
    .border(accent(), border_width)
    .corner_radius(6.px())
}
