//! Non-modal floating Brush Library panel anchored beside the tool rail.
//! Selecting a brush updates the live tool without dimming or blocking the canvas.

use xilem::{
    Color, WidgetView,
    masonry::{
        layout::{AsUnit, UnitPoint},
        properties::{AutoHideScrollBar, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{
        FlexExt, FlexSpacer, ZStackExt, button, flex_col, flex_row, label, portal, sized_box,
        zstack,
    },
};

use crate::{
    app::{
        App,
        widgets::slide::{Offset, Slide},
    },
    brush::Category,
    config::Command,
    text::{self, category as cat_text, common, library as copy},
};

use super::super::{
    FG, Icon, MUTED, SCROLLBAR_GUTTER, STAR_GOLD, accent, control, floating_bg, floating_shadow,
    hairline, hinted, icons, raised_bg, recessed_bg, rule, selected_bg,
};
use super::preview;

const CARD_GAP: f64 = 6.;
const PANEL_PAD: f64 = 11.;
const PANEL_BORDER: f64 = 1.;
const LIST_CHROME_HEIGHT: f64 = 320.;
const MIN_LIST_HEIGHT: f64 = 160.;
const MAX_LIST_HEIGHT: f64 = 420.;
const EMPTY_LIST_HEIGHT: f64 = 64.;
const LIST_PAD_Y: f64 = 4.;

struct Layout {
    columns: usize,
    card_width: f64,
    card_height: f64,
    sample_height: f64,
    name_limit: usize,
}

impl Layout {
    const fn width(&self) -> f64 {
        self.columns as f64 * self.card_width
            + (self.columns - 1) as f64 * CARD_GAP
            + 2. * (PANEL_PAD + PANEL_BORDER)
            + SCROLLBAR_GUTTER
    }
}

const DESKTOP: Layout = Layout {
    columns: 2,
    card_width: 186.,
    card_height: 104.,
    sample_height: 52.,
    name_limit: 19,
};

const COMPACT: Layout = Layout {
    columns: 3,
    card_width: 132.,
    card_height: 86.,
    sample_height: 46.,
    name_limit: 13,
};

fn category_chips(app: &App) -> impl WidgetView<App> + use<> {
    let starred_only = app.brushes.shelf.starred_only;
    let star_count = app.brushes.shelf.starred_count();
    let star_label = if star_count > 0 {
        let count = star_count.to_string();
        text::fmt(cat_text::STARRED_COUNT, &[("count", &count)])
    } else {
        cat_text::STARRED.to_owned()
    };
    let star_chip = button(
        flex_row((
            FlexSpacer::Flex(1.),
            sized_box(icons::tinted(
                if starred_only || star_count > 0 {
                    Icon::StarFilled
                } else {
                    Icon::Star
                },
                copy::STARRED_BRUSHES,
                if starred_only { accent() } else { STAR_GOLD },
            ))
            .dims(12.px()),
            label(star_label)
                .text_size(11.5)
                .color(if starred_only { accent() } else { FG })
                .line_break_mode(LineBreaking::Clip),
            FlexSpacer::Flex(1.),
        ))
        .gap(4.px()),
        |a: &mut App| a.brushes.shelf.filter_starred(),
    )
    .height(25.px())
    .padding(Padding::from_vh(2.px(), 6.px()))
    .background_color(if starred_only {
        selected_bg()
    } else {
        recessed_bg()
    })
    .border(if starred_only { accent() } else { hairline() }, 1.px())
    .corner_radius(6.px())
    .flex(1.);

    let chip = |name: &'static str, category: Option<crate::brush::Category>| {
        let selected = !starred_only && app.brushes.shelf.category == category;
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
    };

    let row_one = flex_row((
        star_chip,
        chip(cat_text::ALL, None),
        chip(cat_text::PENCIL, Some(Category::Pencils)),
        chip(cat_text::INK, Some(Category::Ink)),
    ))
    .gap(4.px());
    let row_two = flex_row(
        [
            (cat_text::PAINT, Some(Category::Paint)),
            (cat_text::SHADE, Some(Category::Tone)),
            (cat_text::HAIR, Some(Category::Hair)),
            (cat_text::DRY, Some(Category::Dry)),
            (cat_text::MINE, Some(Category::Custom)),
        ]
        .into_iter()
        .map(|(name, category)| chip(name, category))
        .collect::<Vec<_>>(),
    )
    .gap(4.px());
    flex_col((row_one, row_two))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(4.px())
}

fn card(app: &App, index: usize, layout: &Layout) -> impl WidgetView<App> + use<> {
    let shelf = &app.brushes.shelf;
    let recipe = &shelf.entries()[index];
    let selected = shelf.active == index;
    let starred = shelf.is_starred(index);
    let settings = if selected {
        app.active_editor().session.brush
    } else {
        shelf.saved_brush(index)
    };
    let size = settings.diameter;
    let base = recipe.brush.diameter;
    let size_text = size.to_string();
    let base_text = base.to_string();
    let caption = if size == base {
        text::fmt(copy::SIZE_PX, &[("size", &size_text)])
    } else {
        text::fmt(
            copy::SIZE_BASE,
            &[("size", &size_text), ("base", &base_text)],
        )
    };
    let name: String = recipe.name.chars().take(layout.name_limit).collect();
    let tip_title = recipe.name.clone();
    let tip_detail = recipe.description();
    let select_btn = button(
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
    .dims((layout.card_width.px(), layout.card_height.px()));

    let star_btn = sized_box(
        button(
            sized_box(icons::tinted(
                if starred {
                    Icon::StarFilled
                } else {
                    Icon::Star
                },
                if starred {
                    copy::UNSTAR_BRUSH
                } else {
                    copy::STAR_BRUSH
                },
                if starred {
                    STAR_GOLD
                } else {
                    MUTED.with_alpha(0.55)
                },
            ))
            .dims(13.px()),
            move |a: &mut App| {
                a.brushes.shelf.toggle_star(index);
            },
        )
        .dims(22.px())
        .padding(4.5.px())
        .background_color(Color::TRANSPARENT)
        .border_width(0.px())
        .corner_radius(5.px()),
    )
    .padding(4.px())
    .alignment(UnitPoint::TOP_RIGHT);

    hinted(zstack((select_btn, star_btn)), tip_title, tip_detail)
}

pub(in crate::app::layout) fn grid(app: &App) -> impl WidgetView<App> + use<> {
    let shelf = &app.brushes.shelf;
    let wide = !app.viewport.compact && !app.viewport.short;
    let layout = if wide { &DESKTOP } else { &COMPACT };
    let indices = shelf.filtered().map(|(index, _)| index).collect::<Vec<_>>();
    let count = indices.len();
    let rows = indices
        .chunks(layout.columns)
        .map(|row| {
            let cards = row
                .iter()
                .map(|&i| card(app, i, layout))
                .collect::<Vec<_>>();
            flex_row(cards).gap(CARD_GAP.px())
        })
        .collect::<Vec<_>>();
    let size_text = app.active_editor().session.brush.diameter.to_string();
    let title = text::fmt(
        copy::TITLE_META,
        &[("name", &shelf.active().name), ("size", &size_text)],
    );
    let max_list_height =
        (app.viewport.height - LIST_CHROME_HEIGHT).clamp(MIN_LIST_HEIGHT, MAX_LIST_HEIGHT);
    let content_height = if rows.is_empty() {
        EMPTY_LIST_HEIGHT
    } else {
        rows.len() as f64 * (layout.card_height + CARD_GAP) + LIST_PAD_Y
    };
    let list_height = content_height.min(max_list_height);
    let empty_note = if shelf.starred_only {
        copy::EMPTY_STARRED
    } else {
        copy::EMPTY_CUSTOM
    };
    let count_caption = match count {
        0 => copy::COUNT_EMPTY.to_owned(),
        1 => copy::COUNT_ONE.to_owned(),
        n => {
            let count_text = n.to_string();
            text::fmt(copy::COUNT_MANY, &[("count", &count_text)])
        }
    };
    let body = flex_col((
        flex_row((
            label(copy::TITLE).text_size(14.).color(FG),
            label(title)
                .text_size(11.5)
                .color(accent())
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            button(
                label(common::CLOSE).text_size(11.5).color(FG),
                |a: &mut App| {
                    a.layer_ui.brushes_open = false;
                },
            )
            .height(25.px())
            .padding(Padding::from_vh(2.px(), 8.px()))
            .background_color(raised_bg())
            .border(hairline(), 1.px())
            .corner_radius(6.px()),
        ))
        .gap(8.px()),
        category_chips(app),
        rule(),
        sized_box(
            portal(
                flex_col((
                    indices.is_empty().then(|| {
                        label(empty_note)
                            .text_size(12.)
                            .color(MUTED)
                            .line_break_mode(LineBreaking::WordWrap)
                            .padding(Padding::from_vh(12.px(), 4.px()))
                    }),
                    rows,
                ))
                .gap(CARD_GAP.px())
                .padding(Padding {
                    left: 0.px(),
                    right: SCROLLBAR_GUTTER.px(),
                    top: (LIST_PAD_Y * 0.5).px(),
                    bottom: (LIST_PAD_Y * 0.5).px(),
                }),
            )
            .constrain_horizontal(true)
            .prop(AutoHideScrollBar(true)),
        )
        .height(list_height.px()),
        rule(),
        flex_row((
            label(count_caption).text_size(11.5).color(MUTED),
            FlexSpacer::Flex(1.),
            control(copy::CREATE_BRUSH, true, |a| {
                a.layer_ui.brushes_open = false;
                a.dispatch(Command::Studio);
            }),
        ))
        .gap(6.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(8.px())
    .padding(PANEL_PAD.px())
    .width(layout.width().px())
    .background_color(floating_bg())
    .corner_radius(10.px())
    .border(hairline(), PANEL_BORDER.px())
    .box_shadow(floating_shadow());
    Slide(body, Offset::Enter)
}
