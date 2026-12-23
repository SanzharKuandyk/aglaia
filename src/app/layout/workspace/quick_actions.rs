//! Compact translucent Quick Actions popover anchored near the canvas pointer.
//! Surfaces frequent toggles, canvas actions and quick ink swatches with live
//! rebound keycaps so stylus and keyboard workflows stay close to the artwork.

use xilem::{
    Color, WidgetView,
    kurbo::{Point, Rect},
    masonry::{
        layout::{AsUnit, Dim},
        properties::{LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{FlexExt, FlexSpacer, button, flex_col, flex_row, label, sized_box},
};

use crate::{
    app::widgets::slide::{Offset, Slide},
    config::Command::{
        self, AlphaLock, Clear, ClipLayer, Cookbook, Finish, Fit, Layouts, Liquify, Mirror,
        QuickActions, Settings, ToggleReference, ValueCheck,
    },
    text::quick_actions as copy,
};

use super::super::{
    App, FG, MUTED, SWATCH_BORDER, accent, floating_bg, floating_shadow, hairline,
    icons::{self, Icon},
    raised_bg, recessed_bg, rule, selected_bg,
};
use super::locked;

const CARD_WIDTH: f64 = 248.;
const CARD_ESTIMATED_HEIGHT: f64 = 278.;
const EDGE_MARGIN: f64 = 12.;
const CURSOR_OFFSET: f64 = 16.;

fn short_key(chord: &str) -> String {
    match chord {
        "Backspace" => "Bksp".into(),
        "Delete" => "Del".into(),
        "Space" => "Spc".into(),
        other => other.to_owned(),
    }
}

fn keycap(text: String, active: bool) -> impl WidgetView<App> + use<> {
    let color = if active { accent() } else { MUTED };
    let bg = if active {
        accent().with_alpha(0.16)
    } else {
        raised_bg().with_alpha(0.85)
    };
    sized_box(
        label(text)
            .text_size(9.5)
            .color(color)
            .line_break_mode(LineBreaking::Clip),
    )
    .padding(Padding::from_vh(1.px(), 4.px()))
    .background_color(bg)
    .border(
        if active {
            accent().with_alpha(0.45)
        } else {
            hairline().with_alpha(0.75)
        },
        1.px(),
    )
    .corner_radius(4.px())
}

fn item(
    app: &App,
    name: &'static str,
    command: Command,
    active: bool,
) -> impl WidgetView<App> + use<> {
    let chord = short_key(&app.shortcuts.map.binding(command).chord);
    let has_key = !chord.is_empty();
    let glyph = match command {
        ValueCheck => Some(Icon::Value),
        Finish => Some(Icon::Finish),
        Liquify => Some(Icon::Liquify),
        _ => None,
    };
    button(
        flex_row((
            glyph.map(|glyph| sized_box(icons::symbol(glyph, name, active)).dims(12.px())),
            label(name)
                .text_size(11.)
                .color(if active { accent() } else { FG })
                .line_break_mode(LineBreaking::Clip),
            FlexSpacer::Flex(1.),
            has_key.then(|| keycap(chord, active)),
        ))
        .gap(3.px()),
        move |a: &mut App| {
            if !locked(a) {
                a.layer_ui.close_quick_actions();
                a.dispatch(command);
            }
        },
    )
    .height(26.px())
    .padding(Padding::from_vh(3.px(), 7.px()))
    .background_color(if active {
        selected_bg()
    } else {
        recessed_bg().with_alpha(0.82)
    })
    .border(
        if active {
            accent().with_alpha(0.7)
        } else {
            hairline().with_alpha(0.75)
        },
        1.px(),
    )
    .corner_radius(6.px())
}

fn swatch_row(app: &App) -> impl WidgetView<App> + use<> {
    let session = &app.active_editor().session;
    let current = session.brush.ink;
    let bound_colors = session
        .document
        .effective_color_set(session.active())
        .map(|(set, _)| set.colors.as_slice())
        .filter(|colors| !colors.is_empty());
    let colors: Vec<[u8; 3]> = if let Some(bound) = bound_colors {
        bound.iter().copied().take(7).collect()
    } else {
        app.color.palette.to_vec()
    };
    let chips = colors
        .into_iter()
        .map(|[r, g, b]| {
            let selected = current[0] == r && current[1] == g && current[2] == b;
            button(label(" "), move |a: &mut App| {
                if !locked(a) {
                    a.layer_ui.close_quick_actions();
                    let s = &mut a.drawing_editor().session;
                    let alpha = s.brush.ink[3];
                    s.brush.ink = [r, g, b, alpha];
                }
            })
            .height(18.px())
            .padding(0.px())
            .background_color(Color::from_rgb8(r, g, b))
            .border(
                if selected { accent() } else { SWATCH_BORDER },
                if selected { 1.5.px() } else { 1.px() },
            )
            .corner_radius(4.px())
            .flex(1.)
        })
        .collect::<Vec<_>>();
    flex_row(chips).gap(5.px())
}

fn clamp_anchor(anchor: Point, view: Rect) -> (f64, f64) {
    let max_x = (view.width() - CARD_WIDTH - EDGE_MARGIN).max(EDGE_MARGIN);
    let max_y = (view.height() - CARD_ESTIMATED_HEIGHT - EDGE_MARGIN).max(EDGE_MARGIN);
    let x = if anchor.x + CURSOR_OFFSET + CARD_WIDTH + EDGE_MARGIN <= view.width() {
        anchor.x + CURSOR_OFFSET
    } else {
        anchor.x - CARD_WIDTH - CURSOR_OFFSET
    };
    let y = anchor.y - CARD_ESTIMATED_HEIGHT * 0.42;
    (x.clamp(EDGE_MARGIN, max_x), y.clamp(EDGE_MARGIN, max_y))
}

pub(super) fn menu(app: &App) -> Option<(impl WidgetView<App> + use<>, (f64, f64))> {
    if !app.layer_ui.quick_actions_open || app.viewport.focus_mode || locked(app) {
        return None;
    }
    let editor = app.active_editor();
    let session = &editor.session;
    let layer = session.current_layer();
    let trigger = short_key(&app.shortcuts.map.binding(QuickActions).chord);
    let card = flex_col((
        flex_row((
            label(copy::TITLE).text_size(12.).color(FG),
            FlexSpacer::Flex(1.),
            (!trigger.is_empty()).then(|| keycap(trigger, false)),
        ))
        .gap(6.px()),
        rule(),
        flex_col((
            flex_row((
                item(app, copy::FLIP_VIEW, Mirror, editor.canvas.mirrored).flex(1.),
                item(app, copy::ALPHA_LOCK, AlphaLock, layer.alpha_locked).flex(1.),
            ))
            .gap(5.px()),
            flex_row((
                item(app, copy::VALUE_CHECK, ValueCheck, app.active_value_check()).flex(1.),
                item(
                    app,
                    copy::LIQUIFY,
                    Liquify,
                    session.liquify_draft().is_some(),
                )
                .flex(1.),
            ))
            .gap(5.px()),
            flex_row((
                item(app, copy::FINISH, Finish, session.finish_draft().is_some()).flex(1.),
                item(app, copy::CLIP_LAYER, ClipLayer, layer.clipped).flex(1.),
            ))
            .gap(5.px()),
            flex_row((
                item(app, copy::CLEAR, Clear, false).flex(1.),
                item(app, copy::FIT_VIEW, Fit, false).flex(1.),
            ))
            .gap(5.px()),
            flex_row((
                item(app, copy::REFERENCE, ToggleReference, app.reference.visible).flex(1.),
                item(app, copy::COOKBOOK, Cookbook, false).flex(1.),
            ))
            .gap(5.px()),
            flex_row((
                item(app, copy::LAYOUT, Layouts, false).flex(1.),
                item(app, copy::SETTINGS, Settings, false).flex(1.),
            ))
            .gap(5.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(5.px()),
        rule(),
        swatch_row(app),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(7.px())
    .width(CARD_WIDTH.px())
    .padding(10.px())
    .background_color(floating_bg())
    .border(hairline(), 1.px())
    .corner_radius(10.px())
    .box_shadow(floating_shadow());

    let view = editor.canvas.viewport.view_rect();
    let positioned = sized_box(Slide(card, Offset::Enter)).dims((Dim::MaxContent, Dim::MaxContent));
    let offset = match app.layer_ui.quick_actions_at {
        Some(anchor) if view.width() > 0. && view.height() > 0. => clamp_anchor(anchor, view),
        _ => (
            ((view.width() - CARD_WIDTH) * 0.5).max(EDGE_MARGIN),
            ((view.height() - CARD_ESTIMATED_HEIGHT) * 0.5).max(EDGE_MARGIN),
        ),
    };
    Some((positioned, offset))
}
