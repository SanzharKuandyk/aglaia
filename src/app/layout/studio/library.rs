//! A family rail on desktop and a compact category strip on small windows.
use xilem::{
    WidgetView,
    masonry::{layout::AsUnit, properties::types::CrossAxisAlignment},
    style::Style,
    view::{FlexExt, FlexSpacer, button, flex_col, flex_row, label, sized_box},
};

use crate::{app::App, brush::Shelf, config::Command};

use super::super::{ACTIVE, FG, MINT, MUTED, PANEL, RAISED, cancel, control};
use super::{CATEGORIES, preview};

struct Layout {
    width: f64,
    height: f64,
    card_width: f64,
    card_height: f64,
    sample_height: f64,
    name_limit: usize,
}

const DESKTOP: Layout = Layout {
    width: 780.,
    height: 576.,
    card_width: 192.,
    card_height: 128.,
    sample_height: 70.,
    name_limit: 19,
};
const COMPACT: Layout = Layout {
    width: 490.,
    height: 504.,
    card_width: 141.,
    card_height: 103.,
    sample_height: 47.,
    name_limit: 14,
};

fn rail(app: &App) -> impl WidgetView<App> + use<> {
    let filters = CATEGORIES.map(|(name, category)| {
        let selected = app.shelf.category == category;
        let count = app
            .shelf
            .entries()
            .iter()
            .filter(|r| category.is_none_or(|c| r.category == c))
            .count();
        button(
            flex_row((
                label(name)
                    .text_size(13.)
                    .color(if selected { MINT } else { FG }),
                FlexSpacer::Flex(1.),
                label(count.to_string()).text_size(12.).color(MUTED),
            )),
            move |a: &mut App| a.shelf.filter(category),
        )
        .height(36.px())
        .padding(9.px())
        .background_color(if selected { ACTIVE } else { PANEL })
        .border_width(0.px())
        .corner_radius(7.px())
    });
    flex_col(Vec::from(filters))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(4.px())
        .width(112.px())
}

fn card(app: &App, index: usize, layout: &Layout) -> impl WidgetView<App> + use<> {
    let shelf = &app.shelf;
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
        format!("{size} px · base {base}")
    };
    let name: String = recipe.name.chars().take(layout.name_limit).collect();
    button(
        flex_col((
            sized_box(preview(settings)).height(layout.sample_height.px()),
            flex_row((
                label(name)
                    .text_size(13.)
                    .color(if selected { MINT } else { FG })
                    .flex(1.),
                selected.then(|| label("✓").text_size(14.).color(MINT)),
            )),
            label(caption).text_size(11.5).color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(2.px()),
        move |a: &mut App| a.select_brush(index),
    )
    .background_color(if selected { ACTIVE } else { RAISED })
    .border(if selected { MINT } else { RAISED }, 1.px())
    .corner_radius(9.px())
    .padding(9.px())
    .dims((layout.card_width.px(), layout.card_height.px()))
}

pub(in crate::app::layout) fn grid(app: &App) -> impl WidgetView<App> + use<> {
    let shelf = &app.shelf;
    let wide = !app.compact && !app.short;
    let layout = if wide { &DESKTOP } else { &COMPACT };
    let page = shelf
        .filtered()
        .skip(shelf.page * Shelf::PAGE_SIZE)
        .take(Shelf::PAGE_SIZE)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let rows = page
        .chunks(Shelf::COLUMNS)
        .map(|row| {
            let cards = row
                .iter()
                .map(|&i| card(app, i, layout))
                .collect::<Vec<_>>();
            flex_row(cards).gap(8.px())
        })
        .collect::<Vec<_>>();
    let title = format!(
        "{}   ·   {} px",
        shelf.active().name,
        app.editor.session.brush.diameter
    );
    let total = shelf.pages();
    let body = flex_col((
        flex_row((
            label("Brush library").text_size(19.).color(FG),
            label(title).text_size(12.5).color(MINT).flex(1.),
            control("Close", false, cancel),
        ))
        .gap(16.px()),
        (!wide).then(|| {
            let filters = CATEGORIES.map(|(name, category)| {
                let selected = shelf.category == category;
                button(
                    label(name)
                        .text_size(12.)
                        .color(if selected { MINT } else { FG }),
                    move |a: &mut App| a.shelf.filter(category),
                )
                .height(28.px())
                .padding(5.px())
                .corner_radius(5.px())
                .border_width(0.px())
                .background_color(if selected { ACTIVE } else { RAISED })
                .flex(1.)
            });
            flex_row(Vec::from(filters)).gap(4.px())
        }),
        flex_row((
            wide.then(|| rail(app)),
            flex_col((
                page.is_empty().then(|| {
                    label("Create a brush to save it here.")
                        .text_size(13.)
                        .color(MUTED)
                }),
                rows,
            ))
            .gap(8.px())
            .flex(1.),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(16.px())
        .flex(1.),
        flex_row((
            (total > 1).then(|| {
                control("Prev", false, |a| {
                    a.shelf.page = a.shelf.page.saturating_sub(1)
                })
            }),
            label(format!("Page {} / {total}", shelf.page + 1))
                .text_size(12.)
                .color(MUTED),
            (total > 1).then(|| {
                control("Next", false, move |a| {
                    a.shelf.page = (a.shelf.page + 1).min(total - 1)
                })
            }),
            FlexSpacer::Flex(1.),
            control("+ Create brush", true, |a| a.run_key(Command::Studio)),
        ))
        .gap(8.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(if wide { 16.px() } else { 8.px() });
    sized_box(body)
        .dims((layout.width.px(), layout.height.px()))
        .padding(24.px())
        .background_color(PANEL)
        .corner_radius(16.px())
        .border(RAISED, 1.px())
}
