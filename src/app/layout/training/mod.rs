//! Training page layout router plus session review and save dialogs.

use xilem::{
    WidgetView,
    masonry::{layout::AsUnit, properties::types::CrossAxisAlignment},
    view::{FlexSpacer, flex_col, flex_row, label, text_input},
};

use crate::{
    app::training::Practice,
    text::{self, common, training as copy},
};

use super::*;

mod controls;
mod hub;
mod shell;
mod widgets;

pub(super) fn content(app: &App) -> impl WidgetView<App> + use<> {
    if let Some(p) = &app.practice {
        shell::content(app, p).boxed()
    } else {
        hub::content(app).boxed()
    }
}

pub(super) fn review(p: &Practice) -> impl WidgetView<App> + use<> {
    let complete = p
        .session
        .sprint_total
        .is_some_and(|t| p.session.completed_rounds >= u16::from(t));
    let rounds = p.session.completed_rounds.max(p.session.round).to_string();
    let marks = p.marks.to_string();
    let summary = text::fmt(
        copy::REVIEW_SUMMARY,
        &[
            ("title", p.spec().title),
            ("rounds", rounds.as_str()),
            ("marks", marks.as_str()),
        ],
    );
    let thumbs_vec: Vec<_> = p
        .rounds
        .iter()
        .filter_map(|r| r.thumb.clone())
        .take(crate::workspace::MAX_SESSION_THUMBS)
        .collect();
    let thumbs = (!thumbs_vec.is_empty()).then(|| {
        let items: Vec<_> = thumbs_vec
            .into_iter()
            .map(|t| {
                sized_box(hub::session_thumb_view(t))
                    .dims((84.px(), 60.px()))
                    .border(hairline(), 1.px())
                    .corner_radius(6.px())
            })
            .collect();
        flex_row(items).gap(6.px())
    });

    let saved = p.session_saved();
    let save_session_btn = control(
        if saved {
            copy::SESSION_SAVED
        } else {
            copy::SAVE_SESSION
        },
        !saved,
        App::save_training_session,
    );

    modal(
        488.0,
        Dim::MaxContent,
        flex_col((
            label(if complete {
                copy::REVIEW_COMPLETE
            } else {
                copy::REVIEW_END
            })
            .text_size(20.0)
            .color(FG),
            label(summary).text_size(14.0).color(accent()),
            thumbs,
            label(copy::REVIEW_ACTIVITY).text_size(12.5).color(FG),
            label(copy::REVIEW_UNTOUCHED).text_size(12.5).color(MUTED),
            FlexSpacer::Fixed(4.px()),
            flex_row((
                control(common::BACK, false, cancel),
                FlexSpacer::Flex(1.),
                control(copy::NEW_SPRINT, false, App::restart_sprint),
                save_session_btn,
                control(
                    if p.unsaved() && !saved {
                        copy::DISCARD_SHEET
                    } else {
                        common::DONE
                    },
                    false,
                    |a| {
                        if a.io.pending != Some(Training) {
                            a.close_practice_to_hub();
                            cancel(a);
                        }
                    },
                ),
            ))
            .gap(6.px()),
            flex_row((
                FlexSpacer::Flex(1.),
                control(copy::CONTINUE_CANVAS, false, |a| {
                    a.overlay = Overlay::None;
                    a.request_promote_practice();
                }),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}

pub(super) fn save(app: &App, p: &Practice) -> impl WidgetView<App> + use<> {
    dialog(
        flex_col((
            label(copy::SAVE_TITLE).text_size(20.0).color(FG),
            label(copy::SAVE_FOLDER).text_size(14.0).color(accent()),
            text_input(p.name.clone(), |a: &mut App, name| {
                if let Some(p) = &mut a.practice {
                    p.name = name;
                }
            }),
            label(if app.io.pending == Some(Training) {
                copy::SAVE_SAVING.to_owned()
            } else if app.notice.is_empty() {
                copy::SAVE_HINT.to_owned()
            } else {
                app.notice.chars().take(55).collect::<String>()
            })
            .text_size(13.0)
            .color(MUTED),
            FlexSpacer::Flex(1.),
            flex_row((
                control(common::CANCEL, false, cancel),
                FlexSpacer::Flex(1.),
                control(copy::SAVE_COPY, true, App::save_practice),
            )),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(12.px()),
    )
}

pub(super) fn reference_modal(app: &App, p: &Practice) -> impl WidgetView<App> + use<> {
    let modal_w = (app.viewport.width - 96.0).clamp(380.0, 720.0);
    let view_h = (app.viewport.height - 170.0).clamp(260.0, 560.0);
    let show_solution = p.session.show_solution()
        && p.session.compare.mode == crate::app::training::CompareMode::SideBySide;

    modal(
        modal_w,
        Dim::MaxContent,
        flex_col((
            flex_row((
                label(p.spec().title).text_size(15.0).color(FG),
                label(p.session.seed_hex()).text_size(11.5).color(MUTED),
                FlexSpacer::Flex(1.),
                control(copy::REROLL, false, App::reroll_practice),
                control(common::CLOSE, false, cancel),
            ))
            .gap(8.px()),
            sized_box(widgets::ref_canvas(p, show_solution, 1.8))
                .dims((Dim::Stretch, Dim::Fixed(view_h.px())))
                .border(hairline(), 1.px())
                .corner_radius(8.px()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px()),
    )
}
