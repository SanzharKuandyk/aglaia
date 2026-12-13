//! The dock names the composite operation explicitly. Hovering a mode previews
//! it live on the canvas without recording history; clicking commits one step.

use xilem::{
    Color, WidgetView,
    masonry::{
        layout::AsUnit,
        properties::{LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{FlexExt, FlexSpacer, button, flex_col, flex_row, label, portal, sized_box},
};

use crate::{
    app::widgets::{
        hover::Hover,
        slide::{Offset, Slide},
    },
    config::Command::{ClipLayer, LockLayer, MarkReference},
    document::{Blend, BlendGroup},
};

use super::{
    App, FG, Icon, MUTED, accent, dock::dock_icon, floating_shadow, hairline, icons, locked,
    raised_bg, selected_bg,
};

pub(super) fn controls(app: &App) -> impl WidgetView<App> + use<> {
    let session = &app.editor.session;
    let layer = session.current_layer();
    let open = app.layer_ui.blend_open;
    let locked_layer = layer.locked;
    let marked = layer.fill_reference;
    let clipped = layer.clipped;
    let flag_label = if marked {
        "Unmark fill reference"
    } else {
        "Use as fill reference"
    };
    let clip_label = if clipped {
        "Release clipping"
    } else {
        "Clip to layer below"
    };
    let (lock, title) = if locked_layer {
        (Icon::Lock, "Unlock layer")
    } else {
        (Icon::Unlock, "Lock layer")
    };
    let active_blend = app.layer_ui.blend_preview.unwrap_or(layer.blend);
    let show_prefix = active_blend == Blend::Normal && app.layout_spec().width >= 196;
    flex_row((
        sized_box(
            button(
                flex_row((
                    show_prefix.then(|| label("Blend").text_size(11.).color(MUTED)),
                    show_prefix.then_some(FlexSpacer::Flex(1.)),
                    label(active_blend.label())
                        .text_size(12.)
                        .color(if active_blend == Blend::Normal {
                            FG
                        } else {
                            accent()
                        })
                        .line_break_mode(LineBreaking::Clip),
                    (!show_prefix).then_some(FlexSpacer::Flex(1.)),
                    sized_box(icons::symbol(Icon::ChevronDown, "Choose blend mode", open))
                        .dims(13.px()),
                ))
                .gap(4.px()),
                |a: &mut App| {
                    if !locked(a) {
                        if a.layer_ui.blend_open {
                            a.layer_ui.close_blend();
                        } else {
                            a.layer_ui.blend_open = true;
                        }
                    }
                },
            )
            .height(24.px())
            .padding(Padding::from_vh(3.px(), 6.px()))
            .corner_radius(6.px())
            .border_width(0.px()),
        )
        .background_color(if open { selected_bg() } else { raised_bg() })
        .border(hairline(), 1.px())
        .corner_radius(6.px())
        .flex(1.),
        dock_icon(Icon::Clip, clip_label, clipped, |a| a.dispatch(ClipLayer)),
        dock_icon(Icon::Flag, flag_label, marked, |a| {
            a.dispatch(MarkReference)
        }),
        dock_icon(lock, title, locked_layer, |a| a.dispatch(LockLayer)),
    ))
    .gap(4.px())
}

pub(super) fn menu(app: &App) -> impl WidgetView<App> + use<> {
    let mode = app.editor.session.current_layer().blend;
    let preview = app.layer_ui.blend_preview;
    let mut items = Vec::new();
    for group in BlendGroup::ALL {
        if group != BlendGroup::Normal {
            items.push(
                sized_box(
                    label(group.label())
                        .text_size(10.5)
                        .color(MUTED.with_alpha(0.75)),
                )
                .padding(Padding::from_vh(3.px(), 6.px()))
                .boxed(),
            );
        }
        for &choice in Blend::ALL.iter().filter(|b| b.group() == group) {
            let current = choice == mode;
            let hovered = preview == Some(choice);
            let row = button(
                flex_row((
                    current.then(|| {
                        sized_box(icons::symbol(Icon::Check, "Current mode", true)).dims(12.px())
                    }),
                    (!current).then(|| FlexSpacer::Fixed(12.px())),
                    label(choice.label())
                        .text_size(12.)
                        .color(if current || hovered { accent() } else { FG })
                        .line_break_mode(LineBreaking::Clip),
                    FlexSpacer::Flex(1.),
                ))
                .gap(5.px()),
                move |a: &mut App| {
                    if a.layer_ui.blend_open && !locked(a) {
                        a.editor.session.set_blend(choice);
                        a.layer_ui.close_blend();
                    }
                },
            )
            .height(25.px())
            .padding(Padding::from_vh(2.px(), 5.px()))
            .background_color(if current {
                selected_bg()
            } else {
                Color::TRANSPARENT
            })
            .corner_radius(5.px())
            .border_width(0.px());
            items.push(
                Hover {
                    child: row,
                    active: !current,
                    on_hover: move |a: &mut App, is_hovered| {
                        if !a.layer_ui.blend_open {
                            return false;
                        }
                        let next = if is_hovered && a.editor.session.current_layer().blend != choice
                        {
                            Some(choice)
                        } else if !is_hovered && a.layer_ui.blend_preview == Some(choice) {
                            None
                        } else {
                            return false;
                        };
                        if a.layer_ui.blend_preview != next {
                            a.layer_ui.blend_preview = next;
                            true
                        } else {
                            false
                        }
                    },
                }
                .boxed(),
            );
        }
    }
    Slide(
        portal(
            flex_col(items)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(1.px())
                .padding(4.px()),
        )
        .constrain_horizontal(true)
        .background_color(raised_bg())
        .corner_radius(8.px())
        .border(hairline(), 1.px())
        .box_shadow(floating_shadow()),
        Offset::Enter,
    )
}
