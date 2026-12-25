//! Full-page Rustdoc-style Cookbook: flush searchable index on the left
//! (brushes grouped by category + tools, layers and workflow topics) and a
//! single spacious documentation page on the right with large live stroke
//! previews, real brush specs, use cases, sibling comparisons, and an
//! interactive scratch pad.

use std::f64::consts::FRAC_PI_4;

use xilem::{
    Color, WidgetView,
    masonry::{
        imaging::Painter,
        layout::AsUnit,
        properties::{AutoHideScrollBar, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{
        FlexExt, FlexSpacer, button, canvas, flex_col, flex_row, label, portal, sized_box,
        text_input,
    },
};

use crate::{
    app::{
        Overlay, Page,
        widgets::{TipOutline, draw_tip_outline},
    },
    brush::{Brush, Category, Quality},
    config::Command,
    text::{category as cat_text, common, cookbook as copy},
};

use super::{
    App, BASE, FG, Icon, MUTED, SCROLLBAR_GUTTER, accent, base_bg, hairline, icons, panel_bg,
    raised_bg, recessed_bg, rule, selected_bg, try_brush,
};

mod diagrams;
mod entries;
mod specimen;

use entries::{ENTRIES, GuideEntry, brush_doc};

const SIDEBAR_WIDTH: f64 = 236.;
const ARTICLE_MAX_WIDTH: f64 = 800.;
const HERO_STROKE_HEIGHT: f64 = 210.;
const HERO_TIP_SIZE: f64 = 96.;
const DIAGRAM_HEIGHT: f64 = 112.;
const SCRATCH_PAD_HEIGHT: f64 = 132.;

const BRUSH_CATEGORIES: [(Category, &str); 7] = [
    (Category::Pencils, cat_text::PENCIL),
    (Category::Ink, cat_text::INK),
    (Category::Paint, cat_text::PAINT),
    (Category::Tone, cat_text::SHADE),
    (Category::Hair, cat_text::HAIR),
    (Category::Dry, cat_text::DRY),
    (Category::Custom, cat_text::MINE),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) enum CookbookSection {
    #[default]
    Brushes,
    Tools,
    Layers,
    Workflow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) enum CookbookItem {
    Brush(String),
    Guide(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) enum CookbookFilter {
    #[default]
    All,
    Brushes,
    Guides,
}

#[derive(Default)]
pub(in crate::app) struct CookbookState {
    pub item: Option<CookbookItem>,
    pub filter: CookbookFilter,
    pub query: String,
    specimen: Option<specimen::SpecimenCache>,
}

impl CookbookState {
    pub(in crate::app) fn clear_cache(&mut self) {
        self.specimen = None;
    }
}

fn category_name(cat: Category) -> &'static str {
    BRUSH_CATEGORIES
        .iter()
        .find(|(c, _)| *c == cat)
        .map_or(cat_text::ALL, |(_, name)| *name)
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
            .text_size(11.)
            .color(accent())
            .line_break_mode(LineBreaking::Clip),
    )
    .padding(Padding::from_vh(2.px(), 6.px()))
    .background_color(selected_bg())
    .border(accent().with_alpha(0.45), 1.px())
    .corner_radius(4.px())
}

fn category_color(cat: Category) -> Color {
    match cat {
        Category::Pencils => Color::from_rgb8(230, 193, 122), // warm graphite amber
        Category::Ink => Color::from_rgb8(95, 211, 232),      // crisp cyan
        Category::Paint => Color::from_rgb8(240, 138, 115),   // coral / vermilion
        Category::Tone => Color::from_rgb8(181, 156, 255),    // soft violet
        Category::Hair => Color::from_rgb8(242, 139, 178),    // rose magenta
        Category::Dry => Color::from_rgb8(221, 165, 110),     // sandy ochre
        Category::Custom => Color::from_rgb8(123, 224, 168),  // lime mint
    }
}

fn section_color(section: CookbookSection) -> Color {
    match section {
        CookbookSection::Brushes => accent(),
        CookbookSection::Tools => Color::from_rgb8(110, 181, 255), // electric sky
        CookbookSection::Layers => Color::from_rgb8(92, 214, 184), // teal mint
        CookbookSection::Workflow => Color::from_rgb8(245, 198, 92), // gold
    }
}

fn badge(text: &'static str, tint: Color) -> impl WidgetView<App> + use<> {
    sized_box(
        label(text)
            .text_size(10.5)
            .color(tint)
            .line_break_mode(LineBreaking::Clip),
    )
    .padding(Padding::from_vh(2.px(), 7.px()))
    .background_color(tint.with_alpha(0.14))
    .border(tint.with_alpha(0.40), 1.px())
    .corner_radius(4.px())
}

fn back_label(page: Page) -> &'static str {
    match page {
        Page::Canvas => copy::BACK_TO_CANVAS,
        Page::Home => copy::BACK_TO_HOME,
        Page::Training => copy::BACK_TO_TRAINING,
        Page::Settings | Page::Cookbook => copy::BACK,
    }
}

fn select_item(app: &mut App, item: CookbookItem) {
    if app.cookbook.item.as_ref() != Some(&item) {
        app.brushes.test_pad.clear();
        app.cookbook.item = Some(item);
    }
}

fn exit_cookbook(app: &mut App, target: Page) {
    app.brushes.test_pad.clear();
    app.cookbook.clear_cache();
    app.page = if target == Page::Cookbook {
        Page::Canvas
    } else {
        target
    };
}

fn resolved_item(app: &App) -> CookbookItem {
    if let Some(item) = &app.cookbook.item {
        match item {
            CookbookItem::Brush(name)
                if app.brushes.shelf.entries().iter().any(|r| &r.name == name) =>
            {
                return item.clone();
            }
            CookbookItem::Guide(i) if *i < ENTRIES.len() => return item.clone(),
            _ => {}
        }
    }
    CookbookItem::Brush(app.brushes.shelf.active().name.clone())
}

fn section_heading(title: &'static str, tint: Color) -> impl WidgetView<App> + use<> {
    flex_row((
        sized_box(label(""))
            .dims(5.px())
            .background_color(tint)
            .corner_radius(2.5.px()),
        label(title)
            .text_size(10.5)
            .color(tint)
            .line_break_mode(LineBreaking::Clip),
    ))
    .gap(6.px())
    .padding(Padding {
        left: 8.px(),
        right: 4.px(),
        top: 9.px(),
        bottom: 2.px(),
    })
}

fn nav_row(
    title: String,
    active: bool,
    tint: Color,
    is_current_brush: bool,
    target: CookbookItem,
) -> impl WidgetView<App> + use<> {
    button(
        flex_row((
            is_current_brush.then(|| {
                sized_box(label(""))
                    .dims(6.px())
                    .background_color(tint)
                    .corner_radius(3.px())
            }),
            label(title)
                .text_size(12.)
                .color(if active { tint } else { FG })
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
        ))
        .gap(7.px()),
        move |a: &mut App| select_item(a, target.clone()),
    )
    .height(23.px())
    .padding(Padding::from_vh(2.px(), 8.px()))
    .background_color(if active {
        tint.with_alpha(0.14)
    } else {
        Color::TRANSPARENT
    })
    .border(
        if active {
            tint.with_alpha(0.48)
        } else {
            Color::TRANSPARENT
        },
        1.px(),
    )
    .corner_radius(5.px())
}

fn sidebar_tree(app: &App, current: &CookbookItem) -> impl WidgetView<App> + use<> {
    let needle = app.cookbook.query.trim().to_lowercase();
    let entries = app.brushes.shelf.entries();
    let active_brush = app.brushes.shelf.active;

    let filter = app.cookbook.filter;
    let show_brushes = matches!(filter, CookbookFilter::All | CookbookFilter::Brushes);
    let show_guides = matches!(filter, CookbookFilter::All | CookbookFilter::Guides);

    let mut items: Vec<Box<xilem::AnyWidgetView<App>>> = Vec::new();
    let mut any_match = false;

    if show_brushes {
        for (cat, cat_label) in BRUSH_CATEGORIES {
            let tint = category_color(cat);
            let mut rows = Vec::new();
            for (i, recipe) in entries.iter().enumerate() {
                if recipe.category != cat {
                    continue;
                }
                let doc = brush_doc(&recipe.name);
                let matches = needle.is_empty()
                    || recipe.name.to_lowercase().contains(&needle)
                    || recipe.description().to_lowercase().contains(&needle)
                    || doc.use_cases.to_lowercase().contains(&needle)
                    || doc.difference.to_lowercase().contains(&needle)
                    || cat_label.to_lowercase().contains(&needle);
                if !matches {
                    continue;
                }
                let target = CookbookItem::Brush(recipe.name.clone());
                let selected = current == &target;
                rows.push(nav_row(
                    recipe.name.clone(),
                    selected,
                    tint,
                    i == active_brush,
                    target,
                ));
            }
            if !rows.is_empty() {
                any_match = true;
                items.push(section_heading(cat_label, tint).boxed());
                items.push(
                    flex_col(rows)
                        .cross_axis_alignment(CrossAxisAlignment::Stretch)
                        .gap(1.px())
                        .boxed(),
                );
            }
        }
    }

    if show_guides {
        for (section, heading) in [
            (CookbookSection::Tools, copy::SECTION_TOOLS),
            (CookbookSection::Layers, copy::SECTION_LAYERS),
            (CookbookSection::Workflow, copy::SECTION_WORKFLOW),
        ] {
            let tint = section_color(section);
            let mut rows = Vec::new();
            for (idx, entry) in ENTRIES.iter().enumerate() {
                if entry.section != section {
                    continue;
                }
                let matches = needle.is_empty()
                    || entry.title.to_lowercase().contains(&needle)
                    || entry.summary.to_lowercase().contains(&needle)
                    || entry.tip.to_lowercase().contains(&needle)
                    || heading.to_lowercase().contains(&needle);
                if !matches {
                    continue;
                }
                let target = CookbookItem::Guide(idx);
                let selected = current == &target;
                rows.push(nav_row(
                    entry.title.to_owned(),
                    selected,
                    tint,
                    false,
                    target,
                ));
            }
            if !rows.is_empty() {
                any_match = true;
                items.push(section_heading(heading, tint).boxed());
                items.push(
                    flex_col(rows)
                        .cross_axis_alignment(CrossAxisAlignment::Stretch)
                        .gap(1.px())
                        .boxed(),
                );
            }
        }
    }

    if !any_match {
        items.push(
            label(copy::EMPTY)
                .text_size(12.)
                .color(MUTED)
                .line_break_mode(LineBreaking::WordWrap)
                .padding(Padding::from_vh(14.px(), 8.px()))
                .boxed(),
        );
    }

    portal(
        flex_col(items)
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(2.px())
            .padding(Padding {
                left: 6.px(),
                right: SCROLLBAR_GUTTER.px(),
                top: 0.px(),
                bottom: 12.px(),
            }),
    )
    .constrain_horizontal(true)
    .prop(AutoHideScrollBar(true))
}

fn sidebar(app: &App, current: &CookbookItem, width: f64) -> impl WidgetView<App> + use<> {
    let return_to = if app.previous_page == Page::Cookbook {
        Page::Canvas
    } else {
        app.previous_page
    };
    let top = flex_col((
        flex_row((
            button(
                flex_row((
                    sized_box(icons::tinted(Icon::ChevronLeft, copy::BACK, MUTED)).dims(13.px()),
                    label(back_label(return_to)).text_size(11.5).color(MUTED),
                ))
                .gap(2.px()),
                move |a: &mut App| exit_cookbook(a, return_to),
            )
            .height(24.px())
            .padding(Padding::from_vh(2.px(), 6.px()))
            .background_color(Color::TRANSPARENT)
            .border_width(0.px())
            .corner_radius(5.px()),
            FlexSpacer::Flex(1.),
            (!app
                .shortcuts
                .map
                .binding(Command::Cookbook)
                .chord
                .is_empty())
            .then(|| {
                keycap(short_chord(
                    &app.shortcuts.map.binding(Command::Cookbook).chord,
                ))
            }),
        ))
        .gap(4.px()),
        flex_row((
            sized_box(icons::tinted(Icon::Book, copy::TITLE, accent())).dims(16.px()),
            label(copy::TITLE).text_size(16.).color(FG),
        ))
        .gap(7.px())
        .padding(Padding::from_vh(2.px(), 4.px())),
        text_input(app.cookbook.query.clone(), |a: &mut App, text| {
            a.cookbook.query = text;
        })
        .placeholder(copy::FILTER_PLACEHOLDER),
        flex_row(
            [
                (CookbookFilter::All, cat_text::ALL),
                (CookbookFilter::Brushes, copy::SECTION_BRUSHES),
                (CookbookFilter::Guides, copy::FILTER_GUIDES),
            ]
            .into_iter()
            .map(|(value, title)| {
                let active = app.cookbook.filter == value;
                button(
                    label(title)
                        .text_size(11.)
                        .color(if active { accent() } else { MUTED })
                        .line_break_mode(LineBreaking::Clip),
                    move |a: &mut App| a.cookbook.filter = value,
                )
                .height(23.px())
                .padding(Padding::from_vh(2.px(), 8.px()))
                .background_color(if active {
                    selected_bg()
                } else {
                    Color::TRANSPARENT
                })
                .border(
                    if active {
                        accent().with_alpha(0.5)
                    } else {
                        Color::TRANSPARENT
                    },
                    1.px(),
                )
                .corner_radius(5.px())
                .flex(1.)
            })
            .collect::<Vec<_>>(),
        )
        .gap(3.px())
        .padding(2.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(6.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(7.px())
    .padding(Padding {
        left: 10.px(),
        right: 10.px(),
        top: 10.px(),
        bottom: 8.px(),
    });

    sized_box(
        flex_col((top, rule(), sidebar_tree(app, current).flex(1.)))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(0.px()),
    )
    .width(width.px())
    .background_color(panel_bg())
}

fn callout(heading: &'static str, body: &'static str) -> impl WidgetView<App> + use<> {
    flex_row((
        sized_box(label(""))
            .width(3.px())
            .background_color(accent().with_alpha(0.85))
            .corner_radius(2.px()),
        flex_col((
            label(heading).text_size(11.).color(accent()),
            label(body)
                .text_size(13.)
                .color(FG)
                .line_break_mode(LineBreaking::WordWrap),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(4.px())
        .padding(Padding::from_vh(10.px(), 12.px()))
        .flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .background_color(selected_bg().with_alpha(0.45))
    .border(accent().with_alpha(0.28), 1.px())
    .corner_radius(7.px())
}

fn doc_section(heading: &'static str, body: &'static str) -> impl WidgetView<App> + use<> {
    flex_col((
        label(heading).text_size(12.).color(MUTED),
        label(body)
            .text_size(13.5)
            .color(FG)
            .line_break_mode(LineBreaking::WordWrap),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Start)
    .gap(5.px())
}

fn stat_cell(name: &'static str, value: String) -> impl WidgetView<App> + use<> {
    flex_row((
        label(name).text_size(10.5).color(MUTED),
        FlexSpacer::Flex(1.),
        label(value)
            .text_size(11.5)
            .color(FG)
            .line_break_mode(LineBreaking::Clip),
    ))
    .gap(4.px())
    .padding(Padding::from_vh(5.px(), 8.px()))
    .background_color(recessed_bg())
    .border(hairline(), 1.px())
    .corner_radius(5.px())
}

fn tip_outline_box(brush: Brush) -> impl WidgetView<App> + use<> {
    let tint = Color::from_rgb8(24, 40, 60);
    let outline = TipOutline::from_brush(brush, 30., 0., true, true);
    let angle = outline.fixed_angle.unwrap_or(FRAC_PI_4);
    sized_box(
        canvas(move |_: &mut App, _, scene, size| {
            let mut painter = Painter::new(scene);
            painter.fill_rect(size.to_rect(), specimen::PAPER);
            draw_tip_outline(
                &mut painter,
                size.to_rect().center(),
                outline,
                angle,
                0.,
                tint,
                1.5,
            );
        })
        .alt_text(copy::TIP_OUTLINE_ALT),
    )
    .dims(HERO_TIP_SIZE.px())
    .padding(1.px())
    .background_color(specimen::PAPER)
    .border(hairline(), 1.px())
    .corner_radius(8.px())
}

fn brush_stats(brush: Brush) -> impl WidgetView<App> + use<> {
    let quality = match brush.quality {
        Quality::Fast => "Fast",
        Quality::Balanced => "Balanced",
        Quality::Fine => "Fine",
    };
    let mut cells: Vec<(&'static str, String)> = vec![
        (copy::STAT_SIZE, format!("{} px", brush.diameter)),
        (copy::STAT_OPACITY, format!("{}%", brush.opacity)),
        (copy::STAT_FLOW, format!("{}%", brush.flow)),
        (copy::STAT_HARDNESS, format!("{}%", brush.hardness)),
        (copy::STAT_PRESSURE_SIZE, format!("{}%", brush.sensitivity)),
        (
            copy::STAT_PRESSURE_OPACITY,
            format!("{}%", brush.opacity_pressure),
        ),
        (copy::STAT_SMOOTHING, format!("{}%", brush.smoothing)),
        (copy::STAT_QUALITY, quality.to_owned()),
    ];
    if brush.grain > 0 {
        cells.push((copy::STAT_GRAIN, format!("{}%", brush.grain)));
    }
    if brush.wet > 0 {
        cells.push((copy::STAT_WET, format!("{}%", brush.wet)));
    }
    if brush.edge_pool > 0 {
        cells.push((copy::STAT_EDGE_POOL, format!("{}%", brush.edge_pool)));
    }
    if brush.tilt_shading > 0 {
        cells.push((copy::STAT_TILT, format!("{}%", brush.tilt_shading)));
    }
    if brush.velocity_taper > 0 {
        cells.push((copy::STAT_TAPER, format!("{}%", brush.velocity_taper)));
    }
    if brush.scatter > 0 {
        cells.push((copy::STAT_SCATTER, format!("{}%", brush.scatter)));
    }
    if brush.jitter > 0 {
        cells.push((copy::STAT_JITTER, format!("{}%", brush.jitter)));
    }
    let rows = cells
        .chunks(3)
        .map(|chunk| {
            let mut row: Vec<Box<xilem::AnyWidgetView<App>>> = chunk
                .iter()
                .map(|(k, v)| stat_cell(k, v.clone()).boxed())
                .collect();
            while row.len() < 3 {
                row.push(sized_box(label("")).boxed());
            }
            flex_row(row.into_iter().map(|v| v.flex(1.)).collect::<Vec<_>>()).gap(5.px())
        })
        .collect::<Vec<_>>();
    flex_col((
        label(copy::HEADING_SETTINGS).text_size(12.).color(MUTED),
        flex_col(rows)
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(5.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(5.px())
}

fn brush_page(app: &App, name: &str) -> impl WidgetView<App> + use<> {
    let entries = app.brushes.shelf.entries();
    let index = entries
        .iter()
        .position(|r| r.name == name)
        .unwrap_or(app.brushes.shelf.active);
    let recipe = &entries[index];
    let brush = recipe.brush;
    let active = index == app.brushes.shelf.active;
    let doc = brush_doc(&recipe.name);
    let cat_label = category_name(recipe.category);
    let cat_tint = category_color(recipe.category);

    let compare_chips: Vec<_> = doc
        .compare
        .iter()
        .filter_map(|&target| {
            let entry = entries.iter().find(|r| r.name == target)?;
            let chip_tint = category_color(entry.category);
            let owned = target.to_owned();
            Some(
                button(
                    flex_row((
                        sized_box(label(""))
                            .dims(5.px())
                            .background_color(chip_tint)
                            .corner_radius(2.5.px()),
                        label(target)
                            .text_size(12.)
                            .color(chip_tint)
                            .line_break_mode(LineBreaking::Clip),
                    ))
                    .gap(6.px()),
                    move |a: &mut App| select_item(a, CookbookItem::Brush(owned.clone())),
                )
                .height(27.px())
                .padding(Padding::from_vh(3.px(), 10.px()))
                .background_color(chip_tint.with_alpha(0.11))
                .border(chip_tint.with_alpha(0.36), 1.px())
                .corner_radius(6.px()),
            )
        })
        .collect();

    let header = flex_row((
        flex_col((
            flex_row((
                badge(cat_label, cat_tint),
                label(format!("{:?}", brush.tip))
                    .text_size(11.)
                    .color(MUTED),
            ))
            .gap(8.px()),
            label(recipe.name.clone()).text_size(24.).color(FG),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(4.px())
        .flex(1.),
        button(
            label(copy::EDIT_IN_STUDIO)
                .text_size(12.)
                .color(FG)
                .line_break_mode(LineBreaking::Clip),
            move |a: &mut App| {
                a.brushes.test_pad.manual = false;
                a.brushes.test_pad.clear();
                a.brushes.name.clear();
                a.overlay = Overlay::Studio(brush);
            },
        )
        .height(30.px())
        .padding(Padding::from_vh(4.px(), 11.px()))
        .background_color(raised_bg())
        .border(hairline(), 1.px())
        .corner_radius(6.px()),
        button(
            label(if active {
                common::ACTIVE
            } else {
                common::USE_ACTION
            })
            .text_size(12.)
            .color(if active { accent() } else { BASE })
            .line_break_mode(LineBreaking::Clip),
            move |a: &mut App| {
                a.select_brush(index);
                exit_cookbook(a, Page::Canvas);
            },
        )
        .height(30.px())
        .padding(Padding::from_vh(4.px(), 13.px()))
        .background_color(if active { selected_bg() } else { accent() })
        .border(accent(), 1.px())
        .corner_radius(6.px()),
    ))
    .gap(8.px());

    let hero = flex_row((
        tip_outline_box(brush),
        sized_box(specimen::view(brush, recipe.name.clone()))
            .height(HERO_STROKE_HEIGHT.px())
            .padding(1.px())
            .background_color(specimen::PAPER)
            .border(hairline(), 1.px())
            .corner_radius(8.px())
            .flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Center)
    .gap(10.px());

    let scratch = flex_col((
        flex_row((
            label(copy::HEADING_TRY).text_size(12.).color(MUTED),
            FlexSpacer::Flex(1.),
            button(
                label(copy::CLEAR_PAD)
                    .text_size(11.)
                    .color(MUTED)
                    .line_break_mode(LineBreaking::Clip),
                |a: &mut App| a.brushes.test_pad.clear(),
            )
            .height(22.px())
            .padding(Padding::from_vh(2.px(), 8.px()))
            .background_color(raised_bg())
            .border(hairline(), 1.px())
            .corner_radius(5.px()),
        )),
        try_brush::drawing_pad_on(
            Brush {
                ink: specimen::SPECIMEN_INK,
                ..brush
            },
            SCRATCH_PAD_HEIGHT,
            false,
            app.pen.settings.touch,
            specimen::PAPER,
        ),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(6.px());

    flex_col((
        header,
        label(recipe.description())
            .text_size(14.)
            .color(MUTED)
            .line_break_mode(LineBreaking::WordWrap),
        hero,
        doc_section(copy::HEADING_USE_CASES, doc.use_cases),
        doc_section(copy::HEADING_DIFFERENCE, doc.difference),
        (!compare_chips.is_empty()).then(|| {
            flex_col((
                label(copy::HEADING_COMPARE).text_size(12.).color(MUTED),
                flex_row(compare_chips).gap(6.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(6.px())
        }),
        callout(copy::HEADING_TIP, doc.tip),
        brush_stats(brush),
        scratch,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(12.px())
}

fn guide_page(app: &App, entry: &'static GuideEntry) -> impl WidgetView<App> + use<> {
    let section_label = match entry.section {
        CookbookSection::Brushes => copy::SECTION_BRUSHES,
        CookbookSection::Tools => copy::SECTION_TOOLS,
        CookbookSection::Layers => copy::SECTION_LAYERS,
        CookbookSection::Workflow => copy::SECTION_WORKFLOW,
    };
    let caps: Vec<_> = entry
        .keys
        .iter()
        .filter_map(|&cmd| {
            let chord = short_chord(&app.shortcuts.map.binding(cmd).chord);
            (!chord.is_empty()).then(|| keycap(chord))
        })
        .collect();
    let action_btn = entry.action.map(|(caption, command)| {
        button(
            label(caption)
                .text_size(12.)
                .color(BASE)
                .line_break_mode(LineBreaking::Clip),
            move |a: &mut App| {
                exit_cookbook(a, Page::Canvas);
                a.dispatch(command);
            },
        )
        .height(30.px())
        .padding(Padding::from_vh(4.px(), 13.px()))
        .background_color(accent())
        .border(accent(), 1.px())
        .corner_radius(6.px())
    });

    flex_col((
        flex_row((
            flex_col((
                badge(section_label, section_color(entry.section)),
                label(entry.title)
                    .text_size(24.)
                    .color(FG)
                    .line_break_mode(LineBreaking::WordWrap),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(4.px())
            .flex(1.),
            action_btn,
        ))
        .gap(8.px()),
        (!caps.is_empty()).then(|| {
            flex_col((
                label(copy::HEADING_SHORTCUTS).text_size(12.).color(MUTED),
                flex_row(caps).gap(6.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(6.px())
        }),
        sized_box(diagrams::view(entry.diagram))
            .height(DIAGRAM_HEIGHT.px())
            .padding(1.px())
            .background_color(BASE)
            .border(hairline(), 1.px())
            .corner_radius(9.px()),
        doc_section(copy::HEADING_OVERVIEW, entry.summary),
        callout(copy::HEADING_TIP, entry.tip),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(16.px())
}

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let current = resolved_item(app);
    let narrow = app.viewport.narrow;
    let article_body = match &current {
        CookbookItem::Brush(name) => brush_page(app, name).boxed(),
        CookbookItem::Guide(idx) => guide_page(app, &ENTRIES[*idx]).boxed(),
    };

    let reader = portal(
        flex_row((
            FlexSpacer::Flex(1.),
            sized_box(article_body)
                .width(
                    (app.viewport.width - if narrow { 32. } else { SIDEBAR_WIDTH + 64. })
                        .clamp(300., ARTICLE_MAX_WIDTH)
                        .px(),
                )
                .padding(Padding {
                    left: 20.px(),
                    right: 20.px(),
                    top: 18.px(),
                    bottom: 24.px(),
                }),
            FlexSpacer::Flex(1.),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start),
    )
    .constrain_horizontal(true)
    .prop(AutoHideScrollBar(true))
    .background_color(base_bg())
    .flex(1.);

    if narrow {
        let picker = sized_box(sidebar(app, &current, app.viewport.width)).height(210.px());
        flex_col((picker, rule(), reader))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(0.px())
            .background_color(base_bg())
            .boxed()
    } else {
        flex_row((
            sidebar(app, &current, SIDEBAR_WIDTH),
            sized_box(label(""))
                .width(1.px())
                .background_color(hairline()),
            reader,
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(0.px())
        .background_color(base_bg())
        .boxed()
    }
}
