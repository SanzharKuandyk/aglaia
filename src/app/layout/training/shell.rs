//! Active drill shell: single slim top strip, compact left tool rail,
//! flush flat right inspector sidebar (Reference preview + Drill/Session tabs)
//! and conditional countdown timer task that unmounts completely when idle.

use std::time::Duration;

use xilem::{
    WidgetView,
    core::fork,
    masonry::{
        layout::{AsUnit, Dim},
        properties::{AutoHideScrollBar, LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    tokio::time::sleep,
    view::{FlexExt, FlexSpacer, button, flex_col, flex_row, label, portal, sized_box, task},
};

use crate::{
    app::{
        App, Overlay,
        screens::CanvasView,
        training::{
            CompareMode, DRAW_PRESETS_SECS, DrillMode, Practice, RefPlacement, SPRINT_PRESETS,
            SidebarTab, TIMER_TICK_MS,
        },
    },
    config::Command::*,
    editor::Tool,
    text::{self, training as copy},
};

use super::super::{
    BASE, FG, Icon, MUTED, accent, bar_bg, hairline, panel_bg, recessed_bg, rule, scrub,
    selected_bg, tinted,
};
use super::controls::drill_controls;
use super::widgets::{
    labeled_control, phase_timer_pill, rail_btn, segmented, sidebar_header, sidebar_ref_pane,
    sidebar_shows_ref, swatch_strip, switch_row,
};

const TIMER_TICK: Duration = Duration::from_millis(TIMER_TICK_MS as u64);
const SIDEBAR_WIDTH: f64 = 264.0;
const TOOL_RAIL_WIDTH: f64 = 44.0;
const TOP_BTN_HEIGHT: f64 = 26.0;

pub(super) fn content(app: &App, p: &Practice) -> impl WidgetView<App> + use<> {
    let ticking = p.session.is_ticking() && matches!(app.overlay, Overlay::None);
    let top = top_strip(app, p);
    let rail = tool_rail(p);
    let show_sidebar = p.sidebar_open && !app.viewport.compact;

    let canvas_area = CanvasView::content(
        &p.editor,
        app.pen.settings.touch,
        app.display.current,
        None,
        None,
        p.value_check,
        app.brushes.size_preview,
        p.overlay_epoch,
    );

    let sidebar = show_sidebar.then(|| {
        flex_row((
            sized_box(label(""))
                .width(1.px())
                .background_color(hairline()),
            right_sidebar(app, p),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(0.px())
    });

    let stage = flex_row((
        rail,
        sized_box(label(""))
            .width(1.px())
            .background_color(hairline()),
        canvas_area.flex(1.),
        sidebar,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px());

    let shell = flex_col((
        top,
        sized_box(label(""))
            .height(1.px())
            .background_color(hairline()),
        stage.flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px());

    fork(
        shell,
        ticking.then(|| {
            task(
                |proxy, _: &mut App| async move {
                    loop {
                        sleep(TIMER_TICK).await;
                        if proxy.message(()).is_err() {
                            break;
                        }
                    }
                },
                |app: &mut App, ()| app.tick_practice(),
            )
        }),
    )
}

fn top_strip(app: &App, p: &Practice) -> impl WidgetView<App> + use<> {
    let spec = p.spec();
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

    let value_ratio = p
        .sheet_dark_pct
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
        });

    let comparing = p.session.show_solution();
    let on_last = p
        .session
        .sprint_total
        .is_some_and(|total| p.session.round >= u16::from(total));

    let back_btn = button(
        flex_row((
            sized_box(tinted(Icon::ChevronLeft, copy::DRILLS_BACK, MUTED)).dims(13.px()),
            (!app.viewport.compact).then(|| label(copy::DRILLS_BACK).text_size(12.0).color(MUTED)),
        ))
        .gap(3.px()),
        |a: &mut App| {
            if a.drawing_editor().busy() {
                return;
            }
            if a.practice.as_ref().is_some_and(Practice::unsaved) {
                a.overlay = Overlay::ReviewPractice;
            } else {
                a.close_practice_to_hub();
            }
        },
    )
    .height(TOP_BTN_HEIGHT.px())
    .padding(Padding::from_vh(2.px(), 7.px()))
    .background_color(xilem::Color::TRANSPARENT)
    .border_width(0.px())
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
    .height(TOP_BTN_HEIGHT.px())
    .padding(Padding::from_vh(2.px(), 10.px()))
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
    .height(TOP_BTN_HEIGHT.px())
    .padding(Padding::from_vh(2.px(), 12.px()))
    .background_color(accent())
    .border_width(0.px())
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
                if let Some(p) = &mut a.practice {
                    p.sidebar_open = !p.sidebar_open;
                    a.mark_chrome_dirty();
                }
            },
        )
        .dims(TOP_BTN_HEIGHT.px())
        .padding(5.px())
        .background_color(if p.sidebar_open {
            selected_bg()
        } else {
            xilem::Color::TRANSPARENT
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
        (!app.viewport.compact).then(|| {
            label(spec.title)
                .text_size(13.0)
                .color(FG)
                .line_break_mode(LineBreaking::Clip)
        }),
        label(round_text).text_size(11.5).color(MUTED),
        FlexSpacer::Flex(1.),
        phase_timer_pill(&p.session),
        FlexSpacer::Flex(1.),
        value_ratio,
        compare_btn,
        next_btn,
        panel_btn.is_some().then(sep),
        panel_btn,
    ))
    .gap(8.px())
    .padding(Padding::from_vh(5.px(), 10.px()))
    .background_color(bar_bg())
}

fn tool_rail(p: &Practice) -> impl WidgetView<App> + use<> {
    let tool = p.editor.tool();
    let swatches = p
        .drill
        .palette()
        .map(|pal| swatch_strip(pal, p.editor.session.brush.ink));
    let size_text = format!("{}", p.editor.session.tool_diameter());
    let size_controls = flex_col((
        button(label("+").text_size(12.0).color(FG), |a: &mut App| {
            a.dispatch(Larger)
        })
        .dims((28.px(), 20.px()))
        .padding(0.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(5.px()),
        label(size_text).text_size(10.5).color(MUTED),
        button(label("−").text_size(12.0).color(FG), |a: &mut App| {
            a.dispatch(Smaller)
        })
        .dims((28.px(), 20.px()))
        .padding(0.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(5.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Center)
    .gap(2.px());

    let rail = flex_col((
        rail_btn(
            Icon::Brush,
            copy::TOOL_BRUSH,
            "B",
            tool == Tool::Brush,
            false,
            |a| a.dispatch(Brush),
        ),
        rail_btn(
            Icon::Eraser,
            copy::TOOL_ERASER,
            "E",
            tool == Tool::Eraser,
            false,
            |a| a.dispatch(Eraser),
        ),
        size_controls,
        rail_btn(
            Icon::Pressure,
            copy::TOOL_STABILIZE,
            "Z",
            p.editor.session.brush.smoothing > 0,
            false,
            |a| a.dispatch(Stabilize),
        ),
        swatches,
        rule(),
        rail_btn(
            Icon::Swap,
            copy::TOOL_FLIP,
            "F",
            p.editor.canvas.mirrored,
            false,
            |a| a.dispatch(Mirror),
        ),
        rail_btn(
            Icon::Value,
            copy::TOOL_VALUE,
            ", U",
            p.value_check,
            false,
            |a| a.dispatch(ValueCheck),
        ),
        rail_btn(Icon::Undo, copy::TOOL_UNDO, "Ctrl+Z", false, false, |a| {
            a.dispatch(Undo)
        }),
        rail_btn(
            Icon::Redo,
            copy::TOOL_REDO,
            "Ctrl+Shift+Z",
            false,
            false,
            |a| a.dispatch(Redo),
        ),
        rail_btn(Icon::Fit, copy::TOOL_FIT, "0", false, false, |a| {
            a.dispatch(Fit)
        }),
        rail_btn(
            Icon::Clear,
            copy::CLEAR_SHEET,
            "Backspace",
            false,
            false,
            App::clear_practice_sheet,
        ),
        FlexSpacer::Flex(1.),
        rail_btn(Icon::Save, copy::SAVE_COPY, "Ctrl+S", false, false, |a| {
            a.dispatch(Save)
        }),
        rail_btn(
            Icon::MoveProject,
            copy::CONTINUE_CANVAS,
            copy::CONTINUE_CANVAS_DETAIL,
            false,
            true,
            App::request_promote_practice,
        ),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Center)
    .gap(5.px())
    .padding(Padding::from_vh(8.px(), 5.px()));

    sized_box(rail)
        .dims((Dim::Fixed(TOOL_RAIL_WIDTH.px()), Dim::Stretch))
        .background_color(panel_bg())
}

/// Flush flat right sidebar matching Aglaia's Canvas dock: compact square
/// Reference pane on top (when active), followed by a crisp 2-tab (`Drill` /
/// `Session`) inspector using full-width segmented controls, native `scrub`
/// sliders and right-aligned toggle switches.
fn right_sidebar(app: &App, p: &Practice) -> impl WidgetView<App> + use<> {
    let has_ref = sidebar_shows_ref(p);
    let ref_height = (app.viewport.height * 0.24).clamp(112.0, 192.0);
    let top_pane = if has_ref {
        sidebar_ref_pane(p, ref_height).boxed()
    } else {
        flex_col((
            sidebar_header(copy::TAB_DRILL, false, p.session.seed_hex()),
            sized_box(label(""))
                .height(1.px())
                .background_color(hairline()),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(0.px())
        .boxed()
    };

    let tabs = sized_box(segmented(
        vec![
            (copy::TAB_DRILL, SidebarTab::Drill),
            (copy::TAB_SESSION, SidebarTab::Session),
        ],
        p.sidebar_tab,
        |a, tab| {
            if let Some(p) = &mut a.practice {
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
        top: 4.px(),
        bottom: 10.px(),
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
    .dims((Dim::Fixed(SIDEBAR_WIDTH.px()), Dim::Stretch))
    .background_color(panel_bg())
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

    flex_col((
        labeled_control(
            copy::MODE_LABEL,
            segmented(modes, p.session.mode, |a, m| {
                if let Some(p) = &mut a.practice {
                    p.session.set_mode(m);
                    p.bump_overlay();
                    a.mark_chrome_dirty();
                }
            }),
        ),
        rule(),
        drill_controls(p),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(7.px())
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

    flex_col((
        (p.session.mode == DrillMode::Flash).then(|| {
            scrub(copy::STUDY_LABEL, study_secs, 5..=30, " s", |a, secs| {
                if let Some(p) = &mut a.practice {
                    p.session.set_study_secs(secs as u16);
                    p.bump_overlay();
                    a.mark_chrome_dirty();
                }
            })
        }),
        labeled_control(
            copy::DRAW_LABEL,
            segmented(draw_items, p.session.draw_secs, |a, s| {
                if let Some(p) = &mut a.practice {
                    p.session.set_draw_secs(s);
                    p.bump_overlay();
                    a.mark_chrome_dirty();
                }
            }),
        ),
        labeled_control(
            copy::SPRINT_LABEL,
            segmented(sprint_items, p.session.sprint_total, |a, total| {
                if let Some(p) = &mut a.practice {
                    p.session.set_sprint_total(total);
                    a.mark_chrome_dirty();
                }
            }),
        ),
        rule(),
        labeled_control(
            copy::COMPARE_MODE_LABEL,
            segmented(
                vec![
                    (copy::COMPARE_GHOST, CompareMode::GhostOverlay),
                    (copy::COMPARE_SPLIT, CompareMode::SideBySide),
                ],
                p.session.preferred_compare,
                |a, cm| {
                    if let Some(p) = &mut a.practice {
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
                if let Some(p) = &mut a.practice {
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
                if let Some(p) = &mut a.practice {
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
                    if let Some(p) = &mut a.practice {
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
    .gap(7.px())
}
