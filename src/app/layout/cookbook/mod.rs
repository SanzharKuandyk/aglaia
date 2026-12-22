//! Interactive Cookbook modal: a concise visual field guide to Insomnia's
//! brushes (with live rendered strokes), tools, layers and speed workflows.

use std::f64::consts::FRAC_PI_4;

use xilem::{
    WidgetView,
    masonry::{
        imaging::Painter,
        layout::{AsUnit, Dim},
        properties::{AutoHideScrollBar, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{
        FlexExt, FlexSpacer, button, canvas, flex_col, flex_row, label, portal, sized_box,
        text_input,
    },
};

use crate::{
    app::widgets::{TipOutline, draw_tip_outline},
    brush::{Brush, Category},
    config::Command,
    text::{self, category as cat_text, common, cookbook as copy},
};

use super::{
    App, BASE, FG, Icon, MUTED, Overlay, accent, cancel, control, hairline, icons, modal,
    raised_bg, recessed_bg, selected_bg, studio,
};

mod diagrams;
mod entries;

use entries::{ENTRIES, GuideEntry, brush_tip};

const MODAL_MIN_WIDTH: f64 = 488.;
const MODAL_MAX_WIDTH: f64 = 840.;
const MODAL_MIN_HEIGHT: f64 = 440.;
const MODAL_MAX_HEIGHT: f64 = 660.;
const TWO_COLUMN_MIN_WIDTH: f64 = 660.;
const BRUSH_VISUAL_HEIGHT: f64 = 58.;
const TIP_PREVIEW_SIZE: f64 = 58.;
const DIAGRAM_HEIGHT: f64 = 68.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) enum CookbookSection {
    #[default]
    Brushes,
    Tools,
    Layers,
    Workflow,
}

impl CookbookSection {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Brushes, copy::SECTION_BRUSHES),
        (Self::Tools, copy::SECTION_TOOLS),
        (Self::Layers, copy::SECTION_LAYERS),
        (Self::Workflow, copy::SECTION_WORKFLOW),
    ];
}

#[derive(Default)]
pub(in crate::app) struct CookbookState {
    pub section: CookbookSection,
    pub brush_category: Option<Category>,
    pub query: String,
}

fn edit_cookbook(app: &mut App, edit: impl FnOnce(&mut CookbookState)) {
    if let Overlay::Cookbook(state) = &mut app.overlay {
        edit(state);
    }
}

fn short_chord(chord: &str) -> String {
    match chord {
        "Backspace" => "Bksp".into(),
        "Delete" => "Del".into(),
        "Ctrl+Space" => "Ctrl+Spc".into(),
        other => other.to_owned(),
    }
}

fn keycap(text: String) -> impl WidgetView<App> + use<> {
    sized_box(
        label(text)
            .text_size(10.)
            .color(accent())
            .line_break_mode(LineBreaking::Clip),
    )
    .padding(Padding::from_vh(1.px(), 5.px()))
    .background_color(selected_bg())
    .border(accent().with_alpha(0.42), 1.px())
    .corner_radius(4.px())
}

fn mini_tip(brush: Brush) -> impl WidgetView<App> + use<> {
    let tint = accent();
    let outline = TipOutline::from_brush(brush, 19., 0., true, true);
    let angle = outline.fixed_angle.unwrap_or(FRAC_PI_4);
    sized_box(
        canvas(move |_: &mut App, _, scene, size| {
            let mut painter = Painter::new(scene);
            painter.fill_rect(size.to_rect(), BASE);
            draw_tip_outline(
                &mut painter,
                size.to_rect().center(),
                outline,
                angle,
                0.,
                tint,
                1.25,
            );
        })
        .alt_text(copy::TIP_OUTLINE_ALT),
    )
    .dims(TIP_PREVIEW_SIZE.px())
    .border(hairline(), 1.px())
    .corner_radius(7.px())
}

fn brush_card(app: &App, index: usize) -> impl WidgetView<App> + use<> {
    let shelf = &app.brushes.shelf;
    let recipe = &shelf.entries()[index];
    let active = index == shelf.active;
    let brush = recipe.brush;
    let tip_text = brush_tip(&recipe.name);
    let size_text = brush.diameter.to_string();
    let mut badges = vec![text::fmt(copy::BADGE_SIZE, &[("size", &size_text)])];
    if brush.edge_pool > 0 {
        let value = brush.edge_pool.to_string();
        badges.push(text::fmt(copy::BADGE_EDGE, &[("value", &value)]));
    } else if brush.wet > 0 {
        let value = brush.wet.to_string();
        badges.push(text::fmt(copy::BADGE_WET, &[("value", &value)]));
    } else if brush.grain >= 50 {
        let value = brush.grain.to_string();
        badges.push(text::fmt(copy::BADGE_GRAIN, &[("value", &value)]));
    }
    let meta = badges.join(" · ");

    flex_col((
        flex_row((
            mini_tip(brush),
            sized_box(studio::preview(brush))
                .height(BRUSH_VISUAL_HEIGHT.px())
                .background_color(BASE)
                .border(hairline(), 1.px())
                .corner_radius(7.px())
                .flex(1.),
        ))
        .gap(6.px()),
        flex_row((
            label(recipe.name.clone())
                .text_size(13.)
                .color(if active { accent() } else { FG })
                .line_break_mode(LineBreaking::Clip),
            label(meta)
                .text_size(10.5)
                .color(MUTED)
                .line_break_mode(LineBreaking::Clip),
            FlexSpacer::Flex(1.),
            button(
                label(if active {
                    common::ACTIVE
                } else {
                    common::USE_ACTION
                })
                .text_size(11.)
                .color(if active { accent() } else { FG }),
                move |a: &mut App| {
                    a.overlay = Overlay::None;
                    a.select_brush(index);
                },
            )
            .height(24.px())
            .padding(Padding::from_vh(2.px(), 9.px()))
            .background_color(if active { selected_bg() } else { raised_bg() })
            .border(if active { accent() } else { hairline() }, 1.px())
            .corner_radius(5.px()),
        ))
        .gap(6.px()),
        label(recipe.description())
            .text_size(11.5)
            .color(MUTED)
            .line_break_mode(LineBreaking::WordWrap),
        label(text::fmt(copy::TIP_PREFIX, &[("tip", tip_text)]))
            .text_size(11.)
            .color(accent().with_alpha(0.92))
            .line_break_mode(LineBreaking::WordWrap),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(6.px())
    .padding(10.px())
    .background_color(recessed_bg())
    .border(
        if active {
            accent().with_alpha(0.75)
        } else {
            hairline()
        },
        1.px(),
    )
    .corner_radius(9.px())
}

fn guide_card(app: &App, entry: &'static GuideEntry) -> impl WidgetView<App> + use<> {
    let caps = entry
        .keys
        .iter()
        .filter_map(|&cmd| {
            let chord = short_chord(&app.shortcuts.map.binding(cmd).chord);
            (!chord.is_empty()).then(|| keycap(chord))
        })
        .collect::<Vec<_>>();
    let action_btn = entry.action.map(|(caption, command)| {
        button(
            label(caption)
                .text_size(11.)
                .color(FG)
                .line_break_mode(LineBreaking::Clip),
            move |a: &mut App| {
                a.overlay = Overlay::None;
                a.dispatch(command);
            },
        )
        .height(24.px())
        .padding(Padding::from_vh(2.px(), 9.px()))
        .background_color(raised_bg())
        .border(hairline(), 1.px())
        .corner_radius(5.px())
    });

    flex_col((
        sized_box(diagrams::view(entry.diagram))
            .height(DIAGRAM_HEIGHT.px())
            .border(hairline(), 1.px())
            .corner_radius(7.px()),
        flex_row((
            label(entry.title)
                .text_size(13.)
                .color(FG)
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            action_btn,
        ))
        .gap(6.px()),
        (!caps.is_empty()).then(|| flex_row(caps).gap(4.px())),
        label(entry.summary)
            .text_size(11.5)
            .color(MUTED)
            .line_break_mode(LineBreaking::WordWrap),
        label(text::fmt(copy::TIP_PREFIX, &[("tip", entry.tip)]))
            .text_size(11.)
            .color(accent().with_alpha(0.92))
            .line_break_mode(LineBreaking::WordWrap),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(6.px())
    .padding(10.px())
    .background_color(recessed_bg())
    .border(hairline(), 1.px())
    .corner_radius(9.px())
}

fn brush_categories(state: &CookbookState) -> impl WidgetView<App> + use<> {
    let items: [(&str, Option<Category>); 8] = [
        (cat_text::ALL, None),
        (cat_text::PENCIL, Some(Category::Pencils)),
        (cat_text::INK, Some(Category::Ink)),
        (cat_text::PAINT, Some(Category::Paint)),
        (cat_text::SHADE, Some(Category::Tone)),
        (cat_text::HAIR, Some(Category::Hair)),
        (cat_text::DRY, Some(Category::Dry)),
        (cat_text::MINE, Some(Category::Custom)),
    ];
    let chips = items
        .into_iter()
        .map(|(name, cat)| {
            let active = state.brush_category == cat;
            button(
                label(name)
                    .text_size(11.)
                    .color(if active { accent() } else { MUTED })
                    .line_break_mode(LineBreaking::Clip),
                move |a: &mut App| edit_cookbook(a, |s| s.brush_category = cat),
            )
            .height(24.px())
            .padding(Padding::from_vh(2.px(), 8.px()))
            .background_color(if active { selected_bg() } else { raised_bg() })
            .border(if active { accent() } else { hairline() }, 1.px())
            .corner_radius(5.px())
        })
        .collect::<Vec<_>>();
    flex_row(chips).gap(4.px())
}

fn section_tabs(state: &CookbookState) -> impl WidgetView<App> + use<> {
    let tabs = CookbookSection::ALL
        .into_iter()
        .map(|(section, name)| {
            let active = state.section == section;
            button(
                label(name)
                    .text_size(11.5)
                    .color(if active { accent() } else { FG })
                    .line_break_mode(LineBreaking::Clip),
                move |a: &mut App| edit_cookbook(a, |s| s.section = section),
            )
            .height(26.px())
            .padding(Padding::from_vh(3.px(), 10.px()))
            .background_color(if active {
                selected_bg()
            } else {
                xilem::Color::TRANSPARENT
            })
            .border_width(0.px())
            .corner_radius(5.px())
        })
        .collect::<Vec<_>>();
    flex_row(tabs)
        .gap(2.px())
        .padding(3.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px())
}

pub(super) fn content(app: &App, state: &CookbookState) -> impl WidgetView<App> + use<> {
    let width = (app.viewport.width - 32.).clamp(MODAL_MIN_WIDTH, MODAL_MAX_WIDTH);
    let height = (app.viewport.height - 48.).clamp(MODAL_MIN_HEIGHT, MODAL_MAX_HEIGHT);
    let columns = if width >= TWO_COLUMN_MIN_WIDTH { 2 } else { 1 };
    let needle = state.query.trim().to_lowercase();
    let trigger = short_chord(&app.shortcuts.map.binding(Command::Cookbook).chord);

    let rows: Vec<_> = if state.section == CookbookSection::Brushes {
        let indices: Vec<usize> = app
            .brushes
            .shelf
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, recipe)| {
                state
                    .brush_category
                    .is_none_or(|cat| recipe.category == cat)
                    && (needle.is_empty()
                        || recipe.name.to_lowercase().contains(&needle)
                        || recipe.description().to_lowercase().contains(&needle)
                        || brush_tip(&recipe.name).to_lowercase().contains(&needle))
            })
            .map(|(i, _)| i)
            .collect();
        indices
            .chunks(columns)
            .map(|chunk| {
                let mut cells = chunk
                    .iter()
                    .map(|&i| brush_card(app, i).boxed().flex(1.))
                    .collect::<Vec<_>>();
                if columns == 2 && cells.len() == 1 {
                    cells.push(sized_box(label("")).boxed().flex(1.));
                }
                flex_row(cells)
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .gap(8.px())
                    .boxed()
            })
            .collect()
    } else {
        let matched: Vec<&'static GuideEntry> = ENTRIES
            .iter()
            .filter(|entry| {
                entry.section == state.section
                    && (needle.is_empty()
                        || entry.title.to_lowercase().contains(&needle)
                        || entry.summary.to_lowercase().contains(&needle)
                        || entry.tip.to_lowercase().contains(&needle))
            })
            .collect();
        matched
            .chunks(columns)
            .map(|chunk| {
                let mut cells = chunk
                    .iter()
                    .map(|&entry| guide_card(app, entry).boxed().flex(1.))
                    .collect::<Vec<_>>();
                if columns == 2 && cells.len() == 1 {
                    cells.push(sized_box(label("")).boxed().flex(1.));
                }
                flex_row(cells)
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .gap(8.px())
                    .boxed()
            })
            .collect()
    };

    let empty = rows.is_empty();
    let header = flex_row((
        sized_box(icons::tinted(Icon::Book, copy::TITLE, accent())).dims(18.px()),
        label(copy::TITLE).text_size(18.).color(FG),
        (!app.viewport.narrow).then(|| {
            label(copy::SUBTITLE)
                .text_size(12.)
                .color(MUTED)
                .line_break_mode(LineBreaking::Clip)
        }),
        FlexSpacer::Flex(1.),
        (!trigger.is_empty()).then(|| keycap(trigger)),
        control(common::DONE, false, cancel),
    ))
    .gap(8.px());

    let controls = if width >= TWO_COLUMN_MIN_WIDTH {
        flex_row((
            section_tabs(state),
            text_input(state.query.clone(), |a: &mut App, text| {
                edit_cookbook(a, |s| s.query = text);
            })
            .placeholder(copy::FILTER_PLACEHOLDER)
            .flex(1.),
        ))
        .gap(8.px())
        .boxed()
    } else {
        flex_col((
            section_tabs(state),
            text_input(state.query.clone(), |a: &mut App, text| {
                edit_cookbook(a, |s| s.query = text);
            })
            .placeholder(copy::FILTER_PLACEHOLDER),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(6.px())
        .boxed()
    };

    let grid = portal(
        flex_col((
            empty.then(|| {
                label(copy::EMPTY)
                    .text_size(12.5)
                    .color(MUTED)
                    .padding(Padding::from_vh(18.px(), 6.px()))
            }),
            rows,
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(8.px())
        .padding(Padding {
            left: 2.px(),
            right: 10.px(),
            top: 2.px(),
            bottom: 2.px(),
        }),
    )
    .constrain_horizontal(true)
    .prop(AutoHideScrollBar(true))
    .flex(1.);

    modal(
        width,
        Dim::Fixed(height.px()),
        flex_col((
            header,
            controls,
            (state.section == CookbookSection::Brushes).then(|| brush_categories(state)),
            grid,
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(9.px()),
    )
}
