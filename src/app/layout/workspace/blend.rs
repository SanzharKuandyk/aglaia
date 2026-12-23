//! Floating spatial rendering panel beside the dock. Every blend mode is
//! visible at once without scrolling. Hovering a mode previews it live on the
//! canvas; clicking commits one history step.

use xilem::{
    WidgetView,
    masonry::{
        layout::AsUnit,
        properties::{LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{FlexExt, FlexSpacer, button, flex_col, flex_row, label, sized_box},
};

use crate::{
    app::widgets::{
        hover::Hover,
        slide::{Offset, Slide},
    },
    config::Command::{ClipLayer, LockLayer, MarkReference},
    document::Blend,
};

use super::{
    App, FG, Icon, MUTED, accent, dock::dock_icon, floating_bg, floating_shadow, hairline, hinted,
    icons, locked, raised_bg, recessed_bg, selected_bg,
};

pub(super) fn controls(app: &App) -> impl WidgetView<App> + use<> {
    let session = &app.active_editor().session;
    let layer = session.current_layer();
    let open = app.layer_ui.blend_open;
    let locked_layer = layer.locked;
    let clipped = layer.clipped;
    let fill_ref = layer.fill_reference;
    let flag_label = if fill_ref {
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
        hinted(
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
                            .dims(12.px()),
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
            .corner_radius(6.px()),
            "Rendering & blend mode",
            ", M · Preview and pick blend modes",
        )
        .flex(1.),
        hinted(
            dock_icon(Icon::Clip, clip_label, clipped, |a| a.dispatch(ClipLayer)),
            clip_label,
            ", C · Mask this layer to the base below",
        ),
        hinted(
            dock_icon(Icon::Flag, flag_label, fill_ref, |a| {
                a.dispatch(MarkReference)
            }),
            flag_label,
            "Use layer lines as Fill boundaries",
        ),
        hinted(
            dock_icon(lock, title, locked_layer, |a| a.dispatch(LockLayer)),
            title,
            ", K · Protect layer from edits",
        ),
    ))
    .gap(4.px())
}

fn chip_label(mode: Blend) -> &'static str {
    match mode {
        Blend::Add => "Add",
        Blend::ColorDodge => "Dodge",
        Blend::Saturation => "Sat",
        Blend::Luminosity => "Luma",
        _ => mode.label(),
    }
}

fn mode_chip(choice: Blend, mode: Blend, preview: Option<Blend>) -> impl WidgetView<App> + use<> {
    let current = choice == mode;
    let hovered = preview == Some(choice);
    let tile = button(
        label(chip_label(choice))
            .text_size(11.5)
            .color(if current || hovered { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        move |a: &mut App| {
            if a.layer_ui.blend_open && !locked(a) {
                a.drawing_editor().session.set_blend(choice);
                a.layer_ui.close_blend();
            }
        },
    )
    .height(26.px())
    .padding(Padding::from_vh(3.px(), 7.px()))
    .background_color(if current {
        selected_bg()
    } else {
        recessed_bg()
    })
    .border(
        if current || hovered {
            accent()
        } else {
            hairline()
        },
        1.px(),
    )
    .corner_radius(6.px());
    Hover {
        child: tile,
        active: !current,
        on_hover: move |a: &mut App, is_hovered| {
            if !a.layer_ui.blend_open {
                return false;
            }
            let next = if is_hovered && a.active_editor().session.current_layer().blend != choice {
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
}

fn group_section(
    title: &'static str,
    modes: &[Blend],
    current: Blend,
    preview: Option<Blend>,
) -> impl WidgetView<App> + use<> {
    let chips = modes
        .iter()
        .map(|&choice| mode_chip(choice, current, preview).flex(1.))
        .collect::<Vec<_>>();
    flex_col((
        label(title).text_size(10.5).color(MUTED),
        flex_row(chips).gap(5.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(4.px())
}

fn layer_toggle(
    text: &'static str,
    active: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text)
            .text_size(11.5)
            .color(if active { accent() } else { FG }),
        click,
    )
    .height(26.px())
    .padding(Padding::from_vh(3.px(), 8.px()))
    .background_color(if active { selected_bg() } else { raised_bg() })
    .border(if active { accent() } else { hairline() }, 1.px())
    .corner_radius(6.px())
}

pub(super) fn menu(app: &App) -> impl WidgetView<App> + use<> {
    let layer = app.active_editor().session.current_layer();
    let mode = layer.blend;
    let preview = app.layer_ui.blend_preview;
    let clipped = layer.clipped;
    let fill_ref = layer.fill_reference;
    let alpha_locked = layer.alpha_locked;
    let is_raster = layer.is_raster();
    let rule = || {
        sized_box(label(""))
            .height(1.px())
            .background_color(hairline())
    };
    let card = flex_col((
        flex_row((
            label("Rendering").text_size(12.5).color(FG),
            label(layer.name.chars().take(16).collect::<String>())
                .text_size(11.5)
                .color(MUTED)
                .line_break_mode(LineBreaking::Clip),
            FlexSpacer::Flex(1.),
            mode_chip(Blend::Normal, mode, preview),
        ))
        .gap(6.px()),
        rule(),
        group_section(
            "Darken",
            &[Blend::Multiply, Blend::ColorBurn, Blend::Darken],
            mode,
            preview,
        ),
        group_section(
            "Lighten & Glow",
            &[Blend::Screen, Blend::Add, Blend::ColorDodge, Blend::Lighten],
            mode,
            preview,
        ),
        group_section(
            "Contrast",
            &[Blend::Overlay, Blend::SoftLight, Blend::HardLight],
            mode,
            preview,
        ),
        group_section(
            "Color",
            &[
                Blend::Hue,
                Blend::Saturation,
                Blend::Color,
                Blend::Luminosity,
            ],
            mode,
            preview,
        ),
        rule(),
        flex_row((
            layer_toggle("Clip to below", clipped, |a| {
                if !locked(a) {
                    a.drawing_editor()
                        .session
                        .toggle_clip()
                        .unwrap_or_else(|e| {
                            a.notice = e.into();
                        });
                }
            })
            .flex(1.),
            layer_toggle("Fill ref", fill_ref, |a| {
                if !locked(a) {
                    a.drawing_editor().session.toggle_fill_reference();
                }
            }),
            is_raster.then(|| {
                layer_toggle("Alpha lock", alpha_locked, |a| {
                    if !locked(a)
                        && let Err(e) = a.drawing_editor().session.toggle_alpha_lock()
                    {
                        a.notice = e.into();
                    }
                })
            }),
        ))
        .gap(5.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(8.px())
    .padding(11.px())
    .width(306.px())
    .background_color(floating_bg())
    .corner_radius(10.px())
    .border(hairline(), 1.px())
    .box_shadow(floating_shadow());
    Slide(card, Offset::Enter)
}
