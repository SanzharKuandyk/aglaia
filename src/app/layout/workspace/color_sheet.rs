//! Spacious non-modal Color Sets side drawer anchored right beside the inspector dock
//! (to the left of the right sidebar, or mirrored to the right when the dock is left).
//! Plan named palettes (Skin, Hair, Outfit…), bind sets to folders/layers, extract dominant
//! colors from artwork, and swap swatches in 1 click without closing or leaving the canvas.

use xilem::{
    AnyWidgetView, Color, WidgetView,
    masonry::{
        layout::{AsUnit, UnitPoint},
        properties::{AutoHideScrollBar, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{FlexExt, FlexSpacer, button, flex_col, flex_row, label, portal, sized_box, text_input},
};

use crate::{
    app::widgets::slide::{Offset, Slide},
    document::{ColorSet, ColorSetId, DEFAULT_LAYER_EXTRACT_COUNT, MAX_SET_SWATCHES},
    text::{self, color_sheet as copy, common},
};

use super::{
    App, BASE, ERROR_RED, FG, Icon, MUTED, SCROLLBAR_GUTTER, SWATCH_BORDER, accent, color,
    floating_bg, floating_shadow, hairline, hinted, icons, locked, recessed_bg, rule, selected_bg,
};

const CHIPS_PER_ROW: usize = 7;
const CHIP_PX: f64 = 28.;
const CHIP_GAP: f64 = 5.;
const CARD_PAD_X: f64 = 9.;
const CARD_BORDER: f64 = 1.;
const DRAWER_PAD: f64 = 10.;
const DRAWER_BORDER: f64 = 1.;
const DRAWER_MARGIN: f64 = 8.;
const DRAWER_MIN_HEIGHT: f64 = 280.;
const DRAWER_MAX_HEIGHT: f64 = 660.;
const FALLBACK_CHROME_HEIGHT: f64 = 136.;
// Size the drawer around its swatch grid, card padding, scrollbar gutter and borders.
const DRAWER_WIDTH: f64 = CHIPS_PER_ROW as f64 * CHIP_PX
    + (CHIPS_PER_ROW - 1) as f64 * CHIP_GAP
    + 2. * (CARD_PAD_X + CARD_BORDER)
    + SCROLLBAR_GUTTER
    + 2. * (DRAWER_PAD + DRAWER_BORDER);

fn toggle_layer_binding(app: &mut App, set_id: ColorSetId) {
    if locked(app) {
        return;
    }
    let session = &mut app.drawing_editor().session;
    let target = session.active();
    let next = if session.current_layer().color_set == Some(set_id) {
        None
    } else {
        Some(set_id)
    };
    session.bind_layer_color_set(target, next);
}

fn create_set_from_input(app: &mut App) {
    let raw = app.color.new_set_name.trim().to_owned();
    let name = if raw.is_empty() {
        let index = (app.active_editor().session.document.color_sets.len() + 1).to_string();
        text::fmt(copy::DEFAULT_SET_NAME, &[("index", &index)])
    } else {
        raw
    };
    let [r, g, b, _] = app.active_editor().session.brush.ink;
    match app
        .drawing_editor()
        .session
        .add_color_set(&name, vec![[r, g, b]])
    {
        Ok(id) => {
            app.color.active_set = Some(id);
            app.color.new_set_name.clear();
            app.color.prune_swatch = false;
            app.notice.clear();
        }
        Err(err) => app.notice = err.into(),
    }
}

fn create_set_from_layer(app: &mut App) {
    let layer_id = app.active_editor().session.active();
    let layer_name = app.active_editor().session.current_layer().name.clone();
    let colors = app
        .active_editor()
        .session
        .document
        .extract_layer_colors(layer_id, DEFAULT_LAYER_EXTRACT_COUNT);
    if colors.is_empty() {
        app.notice = copy::EMPTY_LAYER_EXTRACT.into();
        return;
    }
    for &rgb in colors.iter().rev() {
        app.record_used_color(rgb);
    }
    let name = if app.color.new_set_name.trim().is_empty() {
        layer_name
    } else {
        app.color.new_set_name.trim().to_owned()
    };
    match app.drawing_editor().session.add_color_set(&name, colors) {
        Ok(id) => {
            app.drawing_editor()
                .session
                .bind_layer_color_set(layer_id, Some(id));
            app.color.active_set = Some(id);
            app.color.new_set_name.clear();
            app.color.prune_swatch = false;
            app.notice.clear();
        }
        Err(err) => app.notice = err.into(),
    }
}

fn pill(
    text: impl Into<String>,
    active: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text.into())
            .text_size(11.)
            .color(if active { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        click,
    )
    .height(24.px())
    .padding(Padding::from_vh(2.px(), 8.px()))
    .background_color(if active { selected_bg() } else { recessed_bg() })
    .border(if active { accent() } else { hairline() }, 1.px())
    .corner_radius(6.px())
}

fn swatch_chip(
    rgb: [u8; 3],
    current: [u8; 4],
    prune_from: Option<(ColorSetId, usize)>,
) -> impl WidgetView<App> + use<> {
    let [r, g, b] = rgb;
    let pruning = prune_from.is_some();
    let selected = !pruning && current[0] == r && current[1] == g && current[2] == b;
    let hex = format!("#{r:02X}{g:02X}{b:02X}");
    hinted(
        button(
            label(if pruning { "×" } else { " " })
                .text_size(12.5)
                .color(color::contrast_ink(rgb)),
            move |a: &mut App| {
                if locked(a) {
                    return;
                }
                if let Some((set_id, index)) = prune_from {
                    a.drawing_editor()
                        .session
                        .remove_color_from_set(set_id, index);
                } else {
                    let s = &mut a.drawing_editor().session;
                    let alpha = s.brush.ink[3];
                    s.brush.ink = [r, g, b, alpha];
                }
            },
        )
        .dims(CHIP_PX.px())
        .padding(0.px())
        .background_color(Color::from_rgb8(r, g, b))
        .border(
            if pruning {
                ERROR_RED
            } else if selected {
                accent()
            } else {
                SWATCH_BORDER
            },
            if selected { 2.px() } else { 1.px() },
        )
        .corner_radius(6.px()),
        hex,
        if pruning {
            copy::REMOVE_SWATCH
        } else {
            copy::SET_ACTIVE_INK
        },
    )
}

fn add_ink_chip(set_id: ColorSetId) -> impl WidgetView<App> + use<> {
    hinted(
        button(
            sized_box(icons::tinted(Icon::Add, copy::ADD_INK_TITLE, MUTED)).dims(13.px()),
            move |a: &mut App| {
                if !locked(a) {
                    let [r, g, b, _] = a.active_editor().session.brush.ink;
                    if let Err(err) = a
                        .drawing_editor()
                        .session
                        .add_color_to_set(set_id, [r, g, b])
                    {
                        a.notice = err.into();
                    }
                }
            },
        )
        .dims(CHIP_PX.px())
        .padding(7.5.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(6.px()),
        copy::ADD_INK_TITLE,
        copy::ADD_INK_DETAIL,
    )
}

fn swatch_grid(
    colors: &[[u8; 3]],
    current: [u8; 4],
    set_target: Option<ColorSetId>,
    prune: bool,
) -> impl WidgetView<App> + use<> {
    let mut items: Vec<Box<AnyWidgetView<App>>> = colors
        .iter()
        .enumerate()
        .map(|(index, &rgb)| {
            let prune_from = if prune {
                set_target.map(|id| (id, index))
            } else {
                None
            };
            swatch_chip(rgb, current, prune_from).boxed()
        })
        .collect();
    if let Some(id) = set_target
        && !prune
        && colors.len() < MAX_SET_SWATCHES
    {
        items.push(add_ink_chip(id).boxed());
    }
    let mut rows = Vec::new();
    let mut iter = items.into_iter();
    loop {
        let chunk: Vec<_> = iter.by_ref().take(CHIPS_PER_ROW).collect();
        if chunk.is_empty() {
            break;
        }
        rows.push(flex_row(chunk).gap(CHIP_GAP.px()));
    }
    flex_col(rows)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(CHIP_GAP.px())
}

fn used_section(app: &App) -> impl WidgetView<App> + use<> {
    let current_ink = app.active_editor().session.brush.ink;
    flex_col((
        flex_row((
            label(copy::USED_IN_PROJECT).text_size(12.).color(FG),
            FlexSpacer::Flex(1.),
            pill(copy::FROM_LAYER, false, |a| {
                if !locked(a) {
                    create_set_from_layer(a);
                }
            }),
        ))
        .gap(6.px()),
        if app.color.used_colors.is_empty() {
            label(copy::USED_EMPTY)
                .text_size(11.)
                .color(MUTED)
                .line_break_mode(LineBreaking::WordWrap)
                .boxed()
        } else {
            swatch_grid(&app.color.used_colors, current_ink, None, false).boxed()
        },
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(6.px())
    .padding(Padding::from_vh(8.px(), CARD_PAD_X.px()))
    .background_color(recessed_bg().with_alpha(0.65))
    .border(hairline(), CARD_BORDER.px())
    .corner_radius(8.px())
}

fn set_card(
    app: &App,
    set: &ColorSet,
    bound_info: Option<(ColorSetId, bool)>,
    expanded_controls: bool,
) -> impl WidgetView<App> + use<> {
    let id = set.id;
    let session = &app.active_editor().session;
    let current_ink = session.brush.ink;
    let layer = session.current_layer();
    let directly_bound = layer.color_set == Some(id);
    let inherited = bound_info.is_some_and(|(bid, inh)| bid == id && inh);
    let is_bound = directly_bound || inherited;
    let prune = expanded_controls && app.color.prune_swatch;

    let badge = if directly_bound {
        Some(if layer.is_folder() {
            copy::BADGE_FOLDER
        } else {
            copy::BADGE_LAYER
        })
    } else if inherited {
        Some(copy::BADGE_FROM_FOLDER)
    } else {
        None
    };

    let bind_caption = if directly_bound {
        text::fmt(copy::UNBIND_TARGET, &[("name", &layer.name)])
    } else {
        text::fmt(copy::BIND_TARGET, &[("name", &layer.name)])
    };

    flex_col((
        flex_row((
            label(set.name.clone())
                .text_size(12.5)
                .color(if is_bound { accent() } else { FG })
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            badge.map(|text| {
                label(text)
                    .text_size(10.)
                    .color(accent())
                    .padding(Padding::from_vh(1.px(), 6.px()))
                    .background_color(selected_bg())
                    .corner_radius(4.px())
            }),
            (!expanded_controls).then(|| {
                pill(
                    if directly_bound {
                        copy::UNBIND
                    } else {
                        copy::BIND
                    },
                    directly_bound,
                    move |a| toggle_layer_binding(a, id),
                )
            }),
        ))
        .gap(5.px()),
        if set.colors.is_empty() {
            flex_row((
                add_ink_chip(id),
                label(copy::ADD_INK_HINT).text_size(11.).color(MUTED),
            ))
            .gap(6.px())
            .boxed()
        } else {
            swatch_grid(&set.colors, current_ink, Some(id), prune).boxed()
        },
        expanded_controls.then(|| {
            flex_row((
                pill(bind_caption, directly_bound, move |a| {
                    toggle_layer_binding(a, id)
                })
                .flex(1.),
                (!set.colors.is_empty()).then(|| {
                    pill(
                        if prune { common::DONE } else { common::EDIT },
                        prune,
                        |a| {
                            a.color.prune_swatch = !a.color.prune_swatch;
                        },
                    )
                }),
                pill(common::DELETE, false, move |a| {
                    if !locked(a) {
                        let first = {
                            let s = &mut a.drawing_editor().session;
                            s.delete_color_set(id);
                            s.document.color_sets.first().map(|s| s.id)
                        };
                        a.color.prune_swatch = false;
                        a.color.active_set = first;
                    }
                }),
            ))
            .gap(4.px())
        }),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(7.px())
    .padding(Padding::from_vh(8.px(), CARD_PAD_X.px()))
    .background_color(recessed_bg().with_alpha(0.75))
    .border(
        if is_bound {
            accent().with_alpha(0.6)
        } else {
            hairline()
        },
        CARD_BORDER.px(),
    )
    .corner_radius(8.px())
}

pub(super) fn drawer(app: &App) -> Option<(impl WidgetView<App> + use<>, UnitPoint)> {
    if !app.color.sheet_open || app.viewport.focus_mode || locked(app) {
        return None;
    }
    let editor = app.active_editor();
    let doc = &editor.session.document;
    let bound_info = doc
        .effective_color_set(editor.session.active())
        .map(|(s, inh)| (s.id, inh));
    let focused_id = app.focused_color_set();
    let show_all = app.color.sheet_all;

    let header = flex_row((
        sized_box(icons::tinted(Icon::Palette, copy::TITLE, accent())).dims(15.px()),
        label(copy::TITLE).text_size(13.5).color(FG),
        FlexSpacer::Flex(1.),
        pill(copy::TAB_ACTIVE, !show_all, |a| a.color.sheet_all = false),
        pill(copy::TAB_ALL, show_all, |a| a.color.sheet_all = true),
        button(label("×").text_size(14.).color(MUTED), |a: &mut App| {
            a.color.sheet_open = false;
            a.color.prune_swatch = false;
        })
        .dims(24.px())
        .padding(0.px())
        .background_color(Color::TRANSPARENT)
        .border_width(0.px())
        .corner_radius(6.px()),
    ))
    .gap(4.px());

    let create_row = flex_row((
        text_input(app.color.new_set_name.clone(), |a: &mut App, text| {
            a.color.new_set_name = text;
        })
        .on_enter(|a: &mut App, text| {
            a.color.new_set_name = text;
            create_set_from_input(a);
        })
        .placeholder(copy::NEW_PLACEHOLDER)
        .text_size(11.5)
        .flex(1.),
        button(
            label(copy::ADD_SET).text_size(11.).color(BASE),
            create_set_from_input,
        )
        .height(26.px())
        .padding(Padding::from_vh(2.px(), 9.px()))
        .background_color(accent())
        .border_width(0.px())
        .corner_radius(6.px()),
    ))
    .gap(5.px());

    let mut sections: Vec<Box<AnyWidgetView<App>>> = Vec::new();
    if show_all {
        if doc.color_sets.is_empty() {
            sections.push(
                label(copy::EMPTY_ALL)
                    .text_size(11.5)
                    .color(MUTED)
                    .line_break_mode(LineBreaking::WordWrap)
                    .padding(Padding::from_vh(8.px(), 4.px()))
                    .boxed(),
            );
        } else {
            for set in &doc.color_sets {
                sections.push(set_card(app, set, bound_info, false).boxed());
            }
        }
    } else {
        if doc.color_sets.len() > 1 {
            let mut chip_rows = Vec::new();
            for chunk in doc.color_sets.chunks(3) {
                let row = chunk
                    .iter()
                    .map(|set| {
                        let id = set.id;
                        let selected = focused_id == Some(id);
                        let bound = bound_info.is_some_and(|(bid, _)| bid == id);
                        let caption = if bound {
                            format!("● {}", set.name)
                        } else {
                            set.name.clone()
                        };
                        pill(caption, selected, move |a| {
                            a.color.active_set = Some(id);
                            a.color.prune_swatch = false;
                        })
                        .flex(1.)
                    })
                    .collect::<Vec<_>>();
                chip_rows.push(flex_row(row).gap(4.px()));
            }
            sections.push(
                flex_col(chip_rows)
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .gap(4.px())
                    .boxed(),
            );
        }
        let active_set = focused_id.and_then(|id| doc.color_set(id));
        if let Some(set) = active_set {
            sections.push(set_card(app, set, bound_info, true).boxed());
        } else {
            sections.push(
                flex_col((
                    label(copy::EMPTY_ACTIVE_TITLE).text_size(12.).color(FG),
                    label(copy::EMPTY_ACTIVE_BODY)
                        .text_size(11.)
                        .color(MUTED)
                        .line_break_mode(LineBreaking::WordWrap),
                ))
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(4.px())
                .padding(Padding::from_vh(8.px(), 9.px()))
                .background_color(recessed_bg().with_alpha(0.55))
                .border(hairline(), 1.px())
                .corner_radius(8.px())
                .boxed(),
            );
        }
    }
    sections.push(used_section(app).boxed());

    // Sit neatly beside the inspector dock, leaving clearance for the canvas chrome.
    let view_h = editor.canvas.viewport.view_rect().height();
    let available = if view_h > 0. {
        view_h - 2. * DRAWER_MARGIN
    } else {
        app.viewport.height - FALLBACK_CHROME_HEIGHT
    };
    let panel_height = available.clamp(DRAWER_MIN_HEIGHT, DRAWER_MAX_HEIGHT);
    let body = flex_col((
        header,
        create_row,
        rule(),
        portal(
            flex_col(sections)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(8.px())
                .padding(Padding {
                    left: 0.px(),
                    right: SCROLLBAR_GUTTER.px(),
                    top: 1.px(),
                    bottom: 2.px(),
                }),
        )
        .constrain_horizontal(true)
        .prop(AutoHideScrollBar(true))
        .flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(8.px())
    .padding(DRAWER_PAD.px())
    .dims((DRAWER_WIDTH.px(), panel_height.px()))
    .background_color(floating_bg())
    .border(hairline(), DRAWER_BORDER.px())
    .corner_radius(10.px())
    .box_shadow(floating_shadow());

    // Anchor immediately beside the inspector sidebar (left of right dock, or right of left dock).
    let align = if app.layout_spec().left {
        UnitPoint::TOP_LEFT
    } else {
        UnitPoint::TOP_RIGHT
    };
    Some((
        sized_box(Slide(body, Offset::Enter)).padding(DRAWER_MARGIN.px()),
        align,
    ))
}
