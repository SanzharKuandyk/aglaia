//! Training drill chrome mounted directly inside the real editor workspace:
//! a slim drill strip above the editor's contextual bar and a flush right
//! drill panel (fixed-height Reference preview + Drill/Session tabs).

use xilem::{
    Color, WidgetView,
    masonry::{
        layout::{AsUnit, Dim},
        properties::{AutoHideScrollBar, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{FlexExt, FlexSpacer, button, flex_col, flex_row, label, portal, sized_box},
};

use crate::{
    app::{
        App, Overlay,
        training::{
            CompareMode, DRAW_PRESETS_SECS, DrillMode, Practice, RefPlacement, SPRINT_PRESETS,
            SidebarTab,
        },
    },
    config::Command::Save,
    text::{self, training as copy},
};

use super::super::{
    BASE, FG, Icon, MUTED, accent, bar_bg, hairline, panel_bg, recessed_bg, scrub, selected_bg,
    tinted,
};
use super::controls::drill_controls;
use super::widgets::{
    STRIP_BTN_HEIGHT, labeled_control, pill_chip, section_card, segmented, sidebar_ref_pane,
    swatch_strip, switch_row, timer_controls,
};

pub(in crate::app::layout) const PANEL_WIDTH: f64 = 276.0;
const SHOW_TITLE_MIN_WIDTH: f64 = 620.0;
const SHOW_RATIO_MIN_WIDTH: f64 = 740.0;

pub(in crate::app::layout) fn top_strip(app: &App, available: f64) -> impl WidgetView<App> + use<> {
    let Some(p) = &app.training.practice else {
        return flex_row(()).height(0.px()).boxed();
    };
    let spec = p.spec();
    let show_title = !app.viewport.compact && available >= SHOW_TITLE_MIN_WIDTH;
    let round_str = p.session.round.to_string();
    let round_text = match p.session.sprint_total {
        Some(total) => {
            let t_str = total.to_string();
            text::fmt(
                copy::ROUND_OF,
                &[("round", round_str.as_str()), ("total", t_str.as_str())],
            )
        }
        None => text::fmt(copy::ROUND_SINGLE, &[("round", round_str.as_str())]),
    };

    let value_ratio = (available >= SHOW_RATIO_MIN_WIDTH)
        .then(|| {
            p.sheet_dark_pct
                .zip(p.drill.target_dark_pct())
                .map(|(actual, target)| {
                    let a_str = actual.to_string();
                    let t_str = target.to_string();
                    label(text::fmt(
                        copy::VALUE_RATIO,
                        &[("actual", a_str.as_str()), ("target", t_str.as_str())],
                    ))
                    .text_size(11.5)
                    .color(accent())
                    .line_break_mode(LineBreaking::Clip)
                })
        })
        .flatten();

    let comparing = p.session.show_solution();
    let on_last = p
        .session
        .sprint_total
        .is_some_and(|total| p.session.round >= u16::from(total));

    let back_btn = button(
        flex_row((
            sized_box(tinted(Icon::ChevronLeft, copy::DRILLS_BACK, MUTED)).dims(13.px()),
            (!app.viewport.compact).then(|| {
                label(copy::DRILLS_BACK)
                    .text_size(12.0)
                    .color(MUTED)
                    .line_break_mode(LineBreaking::Clip)
            }),
        ))
        .gap(3.px()),
        |a: &mut App| {
            if a.drawing_editor().busy() {
                return;
            }
            if a.training.practice.as_ref().is_some_and(Practice::unsaved) {
                a.overlay = Overlay::ReviewPractice;
            } else {
                a.close_practice_to_hub();
            }
        },
    )
    .height(STRIP_BTN_HEIGHT.px())
    .padding(Padding::from_vh(0.px(), 8.px()))
    .background_color(Color::TRANSPARENT)
    .border(Color::TRANSPARENT, 1.px())
    .corner_radius(6.px());

    let sep = || {
        sized_box(label(""))
            .dims((1.px(), 14.px()))
            .background_color(hairline())
    };

    let compare_btn = button(
        flex_row((
            sized_box(tinted(
                if comparing {
                    Icon::Hidden
                } else {
                    Icon::Visible
                },
                copy::COMPARE,
                if comparing { accent() } else { FG },
            ))
            .dims(14.px()),
            label(if comparing {
                copy::COMPARE_HIDE
            } else {
                copy::COMPARE
            })
            .text_size(12.0)
            .color(if comparing { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        ))
        .gap(5.px()),
        App::toggle_practice_compare,
    )
    .height(STRIP_BTN_HEIGHT.px())
    .padding(Padding::from_vh(0.px(), 10.px()))
    .background_color(if comparing {
        selected_bg()
    } else {
        recessed_bg()
    })
    .border(
        if comparing {
            accent().with_alpha(0.65)
        } else {
            hairline()
        },
        1.px(),
    )
    .corner_radius(6.px());

    let next_btn = button(
        label(if on_last {
            copy::FINISH_SPRINT
        } else {
            copy::NEXT_ROUND
        })
        .text_size(12.0)
        .color(BASE)
        .line_break_mode(LineBreaking::Clip),
        App::advance_practice,
    )
    .height(STRIP_BTN_HEIGHT.px())
    .padding(Padding::from_vh(0.px(), 12.px()))
    .background_color(accent())
    .border(accent(), 1.px())
    .corner_radius(6.px());

    let panel_btn = (!app.viewport.compact).then(|| {
        button(
            sized_box(tinted(
                Icon::Panel,
                copy::PANEL_TOGGLE,
                if p.sidebar_open { accent() } else { MUTED },
            ))
            .dims(14.px()),
            |a: &mut App| {
                if let Some(p) = &mut a.training.practice {
                    p.sidebar_open = !p.sidebar_open;
                    a.mark_chrome_dirty();
                }
            },
        )
        .dims(STRIP_BTN_HEIGHT.px())
        .padding(5.px())
        .background_color(if p.sidebar_open {
            selected_bg()
        } else {
            Color::TRANSPARENT
        })
        .border(
            if p.sidebar_open {
                accent().with_alpha(0.55)
            } else {
                hairline()
            },
            1.px(),
        )
        .corner_radius(6.px())
    });

    flex_row((
        back_btn,
        sep(),
        show_title.then(|| {
            label(spec.title)
                .text_size(12.5)
                .color(FG)
                .line_break_mode(LineBreaking::Clip)
        }),
        label(round_text)
            .text_size(11.5)
            .color(MUTED)
            .line_break_mode(LineBreaking::Clip),
        FlexSpacer::Flex(1.),
        timer_controls(&p.session),
        FlexSpacer::Flex(1.),
        value_ratio,
        compare_btn,
        next_btn,
        panel_btn.is_some().then(sep),
        panel_btn,
    ))
    .gap(7.px())
    .padding(Padding::from_vh(4.px(), 9.px()))
    .background_color(bar_bg())
    .boxed()
}

/// Flush flat right Training panel mounted alongside the real editor canvas:
/// fixed-height Reference pane on top (zero vertical jump across all modes),
/// followed by a crisp 2-tab (`Drill` / `Session`) inspector.
pub(in crate::app::layout) fn panel(app: &App) -> impl WidgetView<App> + use<> {
    let Some(p) = &app.training.practice else {
        return sized_box(label("")).width(0.px()).boxed();
    };
    // Keep the Reference container mounted at the exact same height across
    // Copy, Memory, Solve and On-canvas states so controls below never jump.
    let ref_height = ((app.viewport.height - 340.0) * 0.55).clamp(108.0, 252.0);
    let top_pane = sidebar_ref_pane(p, ref_height);

    let tabs = sized_box(segmented(
        vec![
            (copy::TAB_DRILL, SidebarTab::Drill),
            (copy::TAB_SESSION, SidebarTab::Session),
        ],
        p.sidebar_tab,
        |a, tab| {
            if let Some(p) = &mut a.training.practice {
                p.sidebar_tab = tab;
                a.mark_chrome_dirty();
            }
        },
    ))
    .padding(Padding {
        top: 8.px(),
        bottom: 4.px(),
        left: 10.px(),
        right: 10.px(),
    });

    let body = match p.sidebar_tab {
        SidebarTab::Drill => drill_tab(p).boxed(),
        SidebarTab::Session => session_tab(p).boxed(),
    };

    let scrollable = portal(sized_box(body).padding(Padding {
        top: 6.px(),
        bottom: 12.px(),
        left: 10.px(),
        right: 10.px(),
    }))
    .constrain_horizontal(true)
    .prop(AutoHideScrollBar(true))
    .dims((Dim::Stretch, Dim::Stretch));

    sized_box(
        flex_col((top_pane, tabs, scrollable.flex(1.)))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(0.px()),
    )
    .dims((Dim::Fixed(PANEL_WIDTH.px()), Dim::Stretch))
    .background_color(panel_bg())
    .boxed()
}

fn drill_tab(p: &Practice) -> impl WidgetView<App> + use<> {
    let spec = p.spec();
    let mut modes = vec![(copy::MODE_COPY, DrillMode::Copy)];
    if spec.supports_flash {
        modes.push((copy::MODE_FLASH, DrillMode::Flash));
    }
    if spec.supports_solve {
        modes.push((copy::MODE_SOLVE, DrillMode::Solve));
    }
    let mode_hint = match p.session.mode {
        DrillMode::Copy => copy::MODE_COPY_HINT,
        DrillMode::Flash => copy::MODE_FLASH_HINT,
        DrillMode::Solve => copy::MODE_SOLVE_HINT,
    };

    let palette_card = p.drill.palette().map(|pal| {
        section_card(
            copy::SECTION_PALETTE,
            swatch_strip(pal, p.editor.session.brush.ink),
        )
    });

    let mode_card = section_card(
        copy::MODE_LABEL,
        flex_col((
            segmented(modes, p.session.mode, |a, m| {
                if let Some(p) = &mut a.training.practice {
                    p.session.set_mode(m);
                    p.bump_overlay();
                    a.mark_chrome_dirty();
                }
            }),
            label(mode_hint)
                .text_size(11.0)
                .color(MUTED)
                .line_break_mode(LineBreaking::WordWrap),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(6.px()),
    );

    let settings_card = section_card(copy::SECTION_SETTINGS, drill_controls(p));

    flex_col((palette_card, mode_card, settings_card))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px())
}

fn session_tab(p: &Practice) -> impl WidgetView<App> + use<> {
    let draw_items: Vec<(&'static str, u16)> = DRAW_PRESETS_SECS
        .iter()
        .map(|&s| {
            let lbl = match s {
                0 => copy::DRAW_FREE,
                30 => copy::DRAW_30S,
                60 => copy::DRAW_1M,
                _ => copy::DRAW_2M,
            };
            (lbl, s)
        })
        .collect();
    let sprint_items: Vec<(&'static str, Option<u8>)> = SPRINT_PRESETS
        .iter()
        .map(|&n| {
            let lbl = match n {
                None => copy::SPRINT_ENDLESS,
                Some(3) => "3",
                Some(5) => "5",
                _ => "10",
            };
            (lbl, n)
        })
        .collect();

    let opacity_pct = (p.session.compare.opacity * 100.0)
        .round()
        .clamp(15.0, 100.0) as u32;
    let study_secs = u32::from(p.session.study_secs).clamp(5, 30);

    let timing_card = section_card(
        copy::SECTION_TIMING,
        flex_col((
            (p.session.mode == DrillMode::Flash).then(|| {
                scrub(copy::STUDY_LABEL, study_secs, 5..=30, " s", |a, secs| {
                    if let Some(p) = &mut a.training.practice {
                        p.session.set_study_secs(secs as u16);
                        p.bump_overlay();
                        a.mark_chrome_dirty();
                    }
                })
            }),
            labeled_control(
                copy::DRAW_LABEL,
                segmented(draw_items, p.session.draw_secs, |a, s| {
                    if let Some(p) = &mut a.training.practice {
                        p.session.set_draw_secs(s);
                        p.bump_overlay();
                        a.mark_chrome_dirty();
                    }
                }),
            ),
            labeled_control(
                copy::SPRINT_LABEL,
                segmented(sprint_items, p.session.sprint_total, |a, total| {
                    if let Some(p) = &mut a.training.practice {
                        p.session.set_sprint_total(total);
                        a.mark_chrome_dirty();
                    }
                }),
            ),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(7.px()),
    );

    let compare_card = section_card(
        copy::SECTION_COMPARE,
        flex_col((
            labeled_control(
                copy::COMPARE_MODE_LABEL,
                segmented(
                    vec![
                        (copy::COMPARE_GHOST, CompareMode::GhostOverlay),
                        (copy::COMPARE_SPLIT, CompareMode::SideBySide),
                    ],
                    p.session.preferred_compare,
                    |a, cm| {
                        if let Some(p) = &mut a.training.practice {
                            p.session.preferred_compare = cm;
                            if p.session.show_solution() {
                                p.session.set_compare_mode(cm);
                            }
                            p.bump_overlay();
                            a.mark_chrome_dirty();
                        }
                    },
                ),
            ),
            scrub(
                copy::COMPARE_OPACITY,
                opacity_pct,
                15..=100,
                "%",
                |a, pct| {
                    if let Some(p) = &mut a.training.practice {
                        p.session.compare.opacity = (pct as f32) / 100.0;
                        p.bump_overlay();
                        a.mark_chrome_dirty();
                    }
                },
            ),
            switch_row(
                copy::CONSTRUCTION_GUIDES,
                p.session.compare.show_construction,
                |a| {
                    if let Some(p) = &mut a.training.practice {
                        p.session.compare.show_construction = !p.session.compare.show_construction;
                        p.bump_overlay();
                        a.mark_chrome_dirty();
                    }
                },
            ),
            (p.session.mode != DrillMode::Solve).then(|| {
                switch_row(
                    copy::REF_ON_CANVAS,
                    p.session.placement == RefPlacement::OnCanvas,
                    |a| {
                        if let Some(p) = &mut a.training.practice {
                            p.session.placement = if p.session.placement == RefPlacement::OnCanvas {
                                RefPlacement::Sidebar
                            } else {
                                RefPlacement::OnCanvas
                            };
                            p.bump_overlay();
                            a.mark_chrome_dirty();
                        }
                    },
                )
            }),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(7.px()),
    );

    let sheet_card = section_card(
        copy::SECTION_SHEET,
        flex_col((
            flex_row((
                pill_chip(copy::CLEAR_SHEET, false, App::clear_practice_sheet).flex(1.),
                pill_chip(copy::SAVE_COPY, false, |a| a.dispatch(Save)).flex(1.),
            ))
            .gap(6.px()),
            pill_chip(copy::CONTINUE_CANVAS, true, App::request_promote_practice),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(6.px()),
    );

    flex_col((timing_card, compare_card, sheet_card))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(10.px())
}
