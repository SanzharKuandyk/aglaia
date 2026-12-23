//! Training Hub: `Drills` (category filters + responsive live-drawn drill grid)
//! and `Sessions` (metadata-only saved session history with lazy-loaded round
//! thumbnails, two-step delete confirmation and one-click seed replay).

use xilem::{
    Color, WidgetView,
    kurbo::Affine,
    masonry::{
        imaging::Painter,
        layout::{AsUnit, Dim},
        properties::{AutoHideScrollBar, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    peniko::{ImageBrush, ImageQuality},
    style::Style,
    view::{FlexExt, FlexSpacer, button, canvas, flex_col, flex_row, label, portal, sized_box},
};

use crate::{
    app::{
        App,
        training::{DrillCategory, DrillKind, HubTab},
    },
    text::{self, training as copy},
    workspace::{MAX_SESSION_THUMBS, SessionThumb, TrainingSessionRecord},
};

use super::super::{
    BASE, ERROR_RED, FG, Icon, MUTED, SCROLLBAR_GUTTER, accent, base_bg, hairline, hinted,
    panel_bg, selected_bg, tinted,
};
use super::widgets::{drill_thumb, pill_chip, segmented};

const HUB_MAX_WIDTH: f64 = 1040.0;
const CARD_THUMB_HEIGHT: f64 = 122.0;
const SESSION_THUMB_W: f64 = 106.0;
const SESSION_THUMB_H: f64 = 76.0;

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    let width = app.viewport.width.max(440.0);
    let inner_width = (width - 48.0).clamp(360.0, HUB_MAX_WIDTH);
    let tab_switch = sized_box(segmented(
        vec![
            (copy::HUB_TAB_DRILLS, HubTab::Drills),
            (copy::HUB_TAB_SESSIONS, HubTab::Sessions),
        ],
        app.training.hub_tab,
        |a, tab| {
            a.training.hub_tab = tab;
            if tab == HubTab::Sessions {
                a.request_training_thumbs();
            } else {
                a.release_training_thumbs();
            }
            a.mark_chrome_dirty();
        },
    ))
    .dims((196.px(), 29.px()));

    let header = flex_row((
        flex_col((
            label(copy::HUB_TITLE).text_size(22.0).color(FG),
            label(copy::HUB_SUBTITLE)
                .text_size(12.5)
                .color(MUTED)
                .line_break_mode(LineBreaking::WordWrap),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .gap(3.px())
        .flex(1.),
        tab_switch,
    ))
    .gap(12.px());

    let body = match app.training.hub_tab {
        HubTab::Drills => drills_body(app, width).boxed(),
        HubTab::Sessions => sessions_body(app).boxed(),
    };

    let hub = flex_col((
        header,
        body.flex(1.),
        label(copy::HUB_FOOTER).text_size(11.5).color(MUTED),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(12.px())
    .padding(Padding::from_vh(18.px(), 20.px()));

    flex_row((
        FlexSpacer::Flex(1.),
        sized_box(hub).dims((Dim::Fixed(inner_width.px()), Dim::Stretch)),
        FlexSpacer::Flex(1.),
    ))
    .background_color(base_bg())
}

fn drills_body(app: &App, width: f64) -> impl WidgetView<App> + use<> {
    let selected_cat = app.training.category;
    let cols = if width >= 960.0 {
        3
    } else if width >= 620.0 {
        2
    } else {
        1
    };

    let mut filter_chips = Vec::with_capacity(DrillCategory::ALL.len() + 1);
    filter_chips.push(
        pill_chip(copy::CAT_ALL, selected_cat.is_none(), |a| {
            a.training.category = None;
            a.mark_chrome_dirty();
        })
        .boxed(),
    );
    for cat in DrillCategory::ALL {
        filter_chips.push(
            pill_chip(
                cat.label(),
                selected_cat == Some(cat),
                move |a: &mut App| {
                    a.training.category = Some(cat);
                    a.mark_chrome_dirty();
                },
            )
            .boxed(),
        );
    }

    let drills: Vec<DrillKind> = DrillKind::ALL
        .into_iter()
        .filter(|kind| selected_cat.is_none_or(|c| kind.spec().category == c))
        .collect();

    let mut rows = Vec::new();
    for chunk in drills.chunks(cols) {
        let mut row_cards: Vec<_> = chunk
            .iter()
            .map(|&kind| thumb_card(kind).boxed().flex(1.))
            .collect();
        while row_cards.len() < cols {
            row_cards.push(sized_box(label("")).boxed().flex(1.));
        }
        rows.push(
            flex_row(row_cards)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .gap(12.px()),
        );
    }

    let grid = flex_col(rows)
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(12.px())
        .padding(Padding {
            top: 4.px(),
            bottom: 16.px(),
            left: 0.px(),
            right: SCROLLBAR_GUTTER.px(),
        });

    flex_col((
        flex_row(filter_chips).gap(6.px()),
        portal(grid)
            .constrain_horizontal(true)
            .prop(AutoHideScrollBar(true))
            .dims((Dim::Stretch, Dim::Stretch))
            .flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(10.px())
}

fn sessions_body(app: &App) -> impl WidgetView<App> + use<> {
    if app.training.sessions.is_empty() {
        let icon_badge = sized_box(tinted(Icon::History, copy::HUB_TAB_SESSIONS, accent()))
            .dims(36.px())
            .padding(9.px())
            .background_color(selected_bg())
            .border(accent().with_alpha(0.38), 1.px())
            .corner_radius(10.px());

        let browse_btn = button(
            label(copy::SESSIONS_BROWSE_DRILLS)
                .text_size(12.0)
                .color(BASE)
                .line_break_mode(LineBreaking::Clip),
            |a: &mut App| {
                a.training.hub_tab = HubTab::Drills;
                a.release_training_thumbs();
                a.mark_chrome_dirty();
            },
        )
        .height(28.px())
        .padding(Padding::from_vh(3.px(), 14.px()))
        .background_color(accent())
        .border_width(0.px())
        .corner_radius(6.px());

        let card = sized_box(
            flex_col((
                icon_badge,
                FlexSpacer::Fixed(2.px()),
                label(copy::SESSIONS_EMPTY_TITLE).text_size(15.5).color(FG),
                label(copy::SESSIONS_EMPTY_BODY)
                    .text_size(12.5)
                    .color(MUTED)
                    .line_break_mode(LineBreaking::WordWrap),
                FlexSpacer::Fixed(6.px()),
                browse_btn,
            ))
            .cross_axis_alignment(CrossAxisAlignment::Center)
            .gap(6.px())
            .padding(Padding::from_vh(28.px(), 26.px()))
            .background_color(panel_bg())
            .border(hairline(), 1.px())
            .corner_radius(10.px()),
        )
        .dims((Dim::Fixed(440.px()), Dim::MaxContent));

        return flex_col((
            FlexSpacer::Fixed(28.px()),
            flex_row((FlexSpacer::Flex(1.), card, FlexSpacer::Flex(1.))),
            FlexSpacer::Flex(1.),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .boxed();
    }

    let cards: Vec<_> = app
        .training
        .sessions
        .iter()
        .map(|record| session_card(app, record))
        .collect();

    let list = flex_col(cards)
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px())
        .padding(Padding {
            top: 4.px(),
            bottom: 16.px(),
            left: 0.px(),
            right: SCROLLBAR_GUTTER.px(),
        });

    portal(list)
        .constrain_horizontal(true)
        .prop(AutoHideScrollBar(true))
        .dims((Dim::Stretch, Dim::Stretch))
        .boxed()
}

fn session_card(app: &App, record: &TrainingSessionRecord) -> impl WidgetView<App> + use<> {
    let kind = DrillKind::from_id(&record.drill_id);
    let title = kind
        .map_or(record.drill_id.as_str(), |k| k.spec().title)
        .to_owned();
    let mode_label = match record.mode.as_str() {
        "memory" => copy::MODE_FLASH,
        "solve" => copy::MODE_SOLVE,
        _ => copy::MODE_COPY,
    };
    let rounds_str = record.rounds.to_string();
    let marks_str = record.marks.to_string();
    let dur_str = format_duration(record.duration_secs);
    let meta = text::fmt(
        copy::SESSION_META,
        &[
            ("rounds", rounds_str.as_str()),
            ("marks", marks_str.as_str()),
            ("duration", dur_str.as_str()),
        ],
    );
    let date = record.date.clone();
    let first_seed = record.entries.first().map(|e| e.seed);
    let session_id = record.id.clone();
    let confirming_delete = app.training.deleting_id.as_deref() == Some(record.id.as_str());

    let mode_badge = sized_box(
        label(mode_label)
            .text_size(10.0)
            .color(accent())
            .line_break_mode(LineBreaking::Clip),
    )
    .padding(Padding::from_vh(2.px(), 6.px()))
    .background_color(selected_bg())
    .border(accent().with_alpha(0.38), 1.px())
    .corner_radius(4.px());

    let practice_btn = kind.map(|k| {
        pill_chip(copy::SESSION_PRACTICE_AGAIN, false, move |a| {
            a.start_drill(k);
        })
    });

    let replay_btn = kind.zip(first_seed).map(|(k, seed)| {
        pill_chip(copy::SESSION_REPLAY_SEED, false, move |a| {
            a.start_drill_with_seed(k, seed);
        })
    });

    // Two-step inline delete prevents accidentally wiping saved history.
    let delete_btn = if confirming_delete {
        let confirm_id = session_id.clone();
        button(
            label(copy::SESSION_CONFIRM_DELETE)
                .text_size(11.0)
                .color(ERROR_RED)
                .line_break_mode(LineBreaking::Clip),
            move |a: &mut App| a.delete_training_session(&confirm_id),
        )
        .height(25.px())
        .padding(Padding::from_vh(3.px(), 8.px()))
        .background_color(ERROR_RED.with_alpha(0.16))
        .border(ERROR_RED.with_alpha(0.65), 1.px())
        .corner_radius(6.px())
        .boxed()
    } else {
        let arm_id = session_id.clone();
        hinted(
            button(
                sized_box(tinted(Icon::Bin, copy::SESSION_DELETE, MUTED)).dims(14.px()),
                move |a: &mut App| {
                    a.training.deleting_id = Some(arm_id.clone());
                    a.mark_chrome_dirty();
                },
            )
            .dims(25.px())
            .padding(5.px())
            .background_color(Color::TRANSPARENT)
            .border(hairline(), 1.px())
            .corner_radius(6.px()),
            copy::SESSION_DELETE,
            "",
        )
        .boxed()
    };

    let thumb_map = app.training.session_thumbs.get(&record.id);
    let thumb_items: Vec<_> = record
        .entries
        .iter()
        .take(MAX_SESSION_THUMBS)
        .enumerate()
        .filter_map(|(idx, entry)| {
            let thumb = thumb_map.and_then(|m| m.get(&idx))?;
            let img = session_thumb_view(thumb.clone());
            let seed = entry.seed;
            Some(if let Some(k) = kind {
                hinted(
                    button(img, move |a: &mut App| a.start_drill_with_seed(k, seed))
                        .dims((SESSION_THUMB_W.px(), SESSION_THUMB_H.px()))
                        .padding(0.px())
                        .background_color(Color::WHITE)
                        .border(hairline(), 1.px())
                        .corner_radius(6.px()),
                    copy::SESSION_REPLAY_SEED,
                    copy::SESSION_THUMB_HINT,
                )
                .boxed()
            } else {
                sized_box(img)
                    .dims((SESSION_THUMB_W.px(), SESSION_THUMB_H.px()))
                    .border(hairline(), 1.px())
                    .corner_radius(6.px())
                    .boxed()
            })
        })
        .collect();
    let thumb_row = (!thumb_items.is_empty()).then(|| flex_row(thumb_items).gap(8.px()));

    flex_col((
        flex_row((
            flex_col((
                flex_row((
                    label(title).text_size(14.0).color(FG),
                    mode_badge,
                    label(date).text_size(11.0).color(MUTED),
                ))
                .gap(8.px()),
                label(meta).text_size(11.5).color(MUTED),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .gap(3.px())
            .flex(1.),
            replay_btn,
            practice_btn,
            delete_btn,
        ))
        .gap(6.px()),
        thumb_row,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(9.px())
    .padding(12.px())
    .background_color(panel_bg())
    .border(hairline(), 1.px())
    .corner_radius(10.px())
}

pub(super) fn session_thumb_view(thumb: SessionThumb) -> impl WidgetView<App> + use<> {
    let image = thumb.to_image_data();
    let img_w = f64::from(image.width.max(1));
    let img_h = f64::from(image.height.max(1));
    canvas(move |_: &mut App, _, scene, size| {
        let mut painter = Painter::new(scene);
        let rect = size.to_rect();
        painter.push_fill_clip(rect);
        painter.fill_rect(rect, Color::WHITE);
        let scale = (rect.width() / img_w).min(rect.height() / img_h);
        let dx = (rect.width() - img_w * scale) * 0.5;
        let dy = (rect.height() - img_h * scale) * 0.5;
        let brush = ImageBrush::new(image.clone()).with_quality(ImageQuality::Medium);
        painter.draw_image(&brush, Affine::translate((dx, dy)) * Affine::scale(scale));
        painter.pop_clip();
    })
    .alt_text(copy::ROUND_THUMB_ALT)
}

fn format_duration(secs: u32) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}m {:02}s", secs / 60, secs % 60)
    }
}

fn thumb_card(kind: DrillKind) -> impl WidgetView<App> + use<> {
    let spec = kind.spec();
    let badge = sized_box(
        label(spec.category.label())
            .text_size(10.0)
            .color(accent())
            .line_break_mode(LineBreaking::Clip),
    )
    .padding(Padding::from_vh(2.px(), 6.px()))
    .background_color(selected_bg())
    .border(accent().with_alpha(0.38), 1.px())
    .corner_radius(4.px());

    let card = flex_col((
        sized_box(drill_thumb(kind))
            .dims((Dim::Stretch, Dim::Fixed(CARD_THUMB_HEIGHT.px())))
            .border(hairline(), 1.px())
            .corner_radius(8.px()),
        flex_row((
            label(spec.title)
                .text_size(14.0)
                .color(FG)
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            badge,
        ))
        .gap(6.px()),
        label(spec.summary)
            .text_size(11.5)
            .color(MUTED)
            .line_break_mode(LineBreaking::WordWrap),
        FlexSpacer::Flex(1.),
        flex_row((
            FlexSpacer::Flex(1.),
            label(copy::START_DRILL).text_size(11.5).color(accent()),
        )),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(7.px())
    .padding(11.px());

    button(card, move |a: &mut App| a.start_drill(kind))
        .background_color(panel_bg())
        .border(hairline(), 1.px())
        .corner_radius(10.px())
        .padding(0.px())
}
