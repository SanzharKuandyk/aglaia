//! The dock names the composite operation explicitly. The shortcut can still
//! cycle modes, but choosing an item here creates at most one history step.

use xilem::{
    WidgetView,
    masonry::{
        layout::AsUnit,
        properties::{Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{FlexExt, FlexSpacer, button, flex_col, flex_row, label, sized_box},
};

use crate::{
    app::widgets::slide::{Offset, Slide},
    config::Command::{LockLayer, MarkReference},
    document::Blend,
};

use super::{
    App, BUTTON_EDGE, FG, Icon, MUTED, RAISED, accent, dock::dock_icon, floating_shadow, icons,
    locked, selected_bg,
};

pub(super) fn controls(app: &App) -> impl WidgetView<App> + use<> {
    let layer = app.editor.session.current_layer();
    let open = app.blend_open;
    let locked_layer = layer.locked;
    let marked = layer.fill_reference;
    let flag_label = if marked {
        "Unmark fill reference"
    } else {
        "Use as fill reference"
    };
    let (lock, title) = if locked_layer {
        (Icon::Lock, "Unlock layer")
    } else {
        (Icon::Unlock, "Lock layer")
    };
    flex_row((
        sized_box(
            button(
                flex_row((
                    (app.layout_spec().width >= 196)
                        .then(|| label("Blend").text_size(11.).color(MUTED)),
                    FlexSpacer::Flex(1.),
                    label(format!("{:?}", layer.blend)).text_size(12.).color(FG),
                    sized_box(icons::symbol(Icon::ChevronDown, "Choose blend mode", open))
                        .dims(14.px()),
                ))
                .gap(5.px()),
                |a: &mut App| {
                    if !locked(a) {
                        a.blend_open = !a.blend_open
                    }
                },
            )
            .height(24.px())
            .padding(Padding::from_vh(3.px(), 6.px()))
            .corner_radius(6.px())
            .border_width(0.px()),
        )
        .background_color(if open { selected_bg() } else { RAISED })
        .corner_radius(6.px())
        .flex(1.),
        dock_icon(Icon::Flag, flag_label, marked, |a| {
            a.dispatch(MarkReference)
        }),
        dock_icon(lock, title, locked_layer, |a| a.dispatch(LockLayer)),
    ))
    .gap(6.px())
}

pub(super) fn menu(app: &App) -> impl WidgetView<App> + use<> {
    let mode = app.editor.session.current_layer().blend;
    let rows = [
        (Blend::Normal, "Default"),
        (Blend::Multiply, "Darken"),
        (Blend::Screen, "Lighten"),
    ]
    .map(|(choice, hint)| {
        let current = choice == mode;
        button(
            flex_row((
                current.then(|| {
                    sized_box(icons::symbol(Icon::Check, "Current mode", true)).dims(13.px())
                }),
                (!current).then(|| FlexSpacer::Fixed(13.px())),
                label(format!("{choice:?}"))
                    .text_size(12.)
                    .color(if current { accent() } else { FG }),
                FlexSpacer::Flex(1.),
                label(hint).text_size(11.).color(MUTED),
            ))
            .gap(4.px()),
            move |a: &mut App| {
                if a.blend_open && !locked(a) {
                    a.editor.session.set_blend(choice);
                    a.blend_open = false;
                }
            },
        )
        .height(26.px())
        .padding(Padding::from_vh(3.px(), 4.px()))
        .background_color(if current { selected_bg() } else { RAISED })
        .corner_radius(5.px())
        .border_width(0.px())
    });
    Slide(
        flex_col(Vec::from(rows))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(1.px())
            .padding(3.px())
            .background_color(RAISED)
            .corner_radius(8.px())
            .border(BUTTON_EDGE, 1.px())
            .box_shadow(floating_shadow()),
        Offset::Enter,
    )
}
