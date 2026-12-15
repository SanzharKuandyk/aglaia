//! Non-modal floating Brush Library panel anchored beside the tool rail.
//! Selecting a brush updates the live tool without dimming or blocking the canvas.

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
    app::{
        App,
        widgets::slide::{Offset, Slide},
    },
    brush::Shelf,
    config::Command,
};

use super::super::{
    FG, MUTED, accent, control, floating_bg, floating_shadow, hairline, hinted, raised_bg,
    recessed_bg, selected_bg,
};
use super::{CATEGORIES, preview};

struct Layout {
    width: f64,
    columns: usize,
    card_width: f64,
    card_height: f64,
    sample_height: f64,
    name_limit: usize,
}

const DESKTOP: Layout = Layout {
    width: 404.,
    columns: 2,
    card_width: 186.,
    card_height: 104.,
    sample_height: 52.,
    name_limit: 19,
};

const COMPACT: Layout = Layout {
    width: 430.,
    columns: 3,
    card_width: 132.,
    card_height: 86.,
    sample_height: 46.,
    name_limit: 13,
};

fn category_chips(app: &App) -> impl WidgetView<App> + use<> {
    let make_row = |slice: &[(&'static str, Option<crate::brush::Category>)]| {
        let buttons = slice
            .iter()
            .map(|&(name, category)| {
                let selected = app.brushes.shelf.category == category;
                button(
                    label(name)
                        .text_size(11.5)
                        .color(if selected { accent() } else { FG })
                        .line_break_mode(LineBreaking::Clip),
                    move |a: &mut App| a.brushes.shelf.filter(category),
                )
                .height(25.px())
                .padding(Padding::from_vh(2.px(), 6.px()))
                .background_color(if selected {
                    selected_bg()
                } else {
                    recessed_bg()
                })
                .border(if selected { accent() } else { hairline() }, 1.px())
                .corner_radius(6.px())
                .flex(1.)
            })
            .collect::<Vec<_>>();
        flex_row(buttons).gap(4.px())
    };
    flex_col((make_row(&CATEGORIES[..4]), make_row(&CATEGORIES[4..])))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(4.px())
}

fn card(app: &App, index: usize, layout: &Layout) -> impl WidgetView<App> + use<> {
    let shelf = &app.brushes.shelf;
    let recipe = &shelf.entries()[index];
    let selected = shelf.active == index;
    let settings = if selected {
        app.editor.session.brush
    } else {
        shelf.saved_brush(index)
    };
    let size = settings.diameter;
    let base = recipe.brush.diameter;
    let caption = if size == base {
        format!("{size} px")
    } else {
        format!("{size} px · {base}")
    };
    let name: String = recipe.name.chars().take(layout.name_limit).collect();
    let tip_title = recipe.name.clone();
    let tip_detail = recipe.description();
    hinted(
        button(
            flex_col((
                sized_box(preview(settings)).height(layout.sample_height.px()),
                flex_row((
                    label(name)
                        .text_size(12.)
                        .color(if selected { accent() } else { FG })
                        .line_break_mode(LineBreaking::Clip)
                        .flex(1.),
                    selected.then(|| label("✓").text_size(12.5).color(accent())),
                )),
                label(caption).text_size(10.5).color(MUTED),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(2.px()),
            move |a: &mut App| a.select_brush(index),
        )
        .background_color(if selected {
            selected_bg()
        } else {
            recessed_bg()
        })
        .border(if selected { accent() } else { hairline() }, 1.px())
        .corner_radius(8.px())
        .padding(7.px())
        .dims((layout.card_width.px(), layout.card_height.px())),
        tip_title,
        tip_detail,
    )
}

pub(in crate::app::layout) fn grid(app: &App) -> impl WidgetView<App> + use<> {
    let shelf = &app.brushes.shelf;
    let wide = !app.viewport.compact && !app.viewport.short;
    let layout = if wide { &DESKTOP } else { &COMPACT };
    let page = shelf
        .filtered()
        .skip(shelf.page * Shelf::PAGE_SIZE)
        .take(Shelf::PAGE_SIZE)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let rows = page
        .chunks(layout.columns)
        .map(|row| {
            let cards = row
                .iter()
                .map(|&i| card(app, i, layout))
                .collect::<Vec<_>>();
            flex_row(cards).gap(6.px())
        })
        .collect::<Vec<_>>();
    let title = format!(
        "{} · {} px",
        shelf.active().name,
        app.editor.session.brush.diameter
    );
    let total = shelf.pages();
    let rule = || {
        sized_box(label(""))
            .height(1.px())
            .background_color(hairline())
    };
    let body = flex_col((
        flex_row((
            label("Brushes").text_size(14.).color(FG),
            label(title)
                .text_size(11.5)
                .color(accent())
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            button(label("Close").text_size(11.5).color(FG), |a: &mut App| {
                a.layer_ui.brushes_open = false;
            })
            .height(25.px())
            .padding(Padding::from_vh(2.px(), 8.px()))
            .background_color(raised_bg())
            .border(hairline(), 1.px())
            .corner_radius(6.px()),
        ))
        .gap(8.px()),
        category_chips(app),
        rule(),
        flex_col((
            page.is_empty().then(|| {
                label("Create a brush to save it here.")
                    .text_size(12.)
                    .color(MUTED)
            }),
            rows,
        ))
        .gap(6.px()),
        rule(),
        flex_row((
            (total > 1).then(|| {
                control("Prev", false, |a| {
                    a.brushes.shelf.page = a.brushes.shelf.page.saturating_sub(1)
                })
            }),
            label(format!("Page {} / {total}", shelf.page + 1))
                .text_size(11.5)
                .color(MUTED),
            (total > 1).then(|| {
                control("Next", false, move |a| {
                    a.brushes.shelf.page = (a.brushes.shelf.page + 1).min(total - 1)
                })
            }),
            FlexSpacer::Flex(1.),
            control("+ Create brush", true, |a| {
                a.layer_ui.brushes_open = false;
                a.dispatch(Command::Studio);
            }),
        ))
        .gap(6.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(8.px())
    .padding(11.px())
    .width(layout.width.px())
    .background_color(floating_bg())
    .corner_radius(10.px())
    .border(hairline(), 1.px())
    .box_shadow(floating_shadow());
    Slide(body, Offset::Enter)
}
