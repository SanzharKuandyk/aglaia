//! Shared reusable training UI components aligned with Aglaia's native dock
//! and settings controls: unified segmented tracks, right-aligned switches,
//! explicit timer controls, swatch strips and fixed-height reference panes.

use xilem::{
    Color, WidgetView,
    core::memoize,
    masonry::{
        imaging::Painter,
        layout::{AsUnit, Dim},
        properties::{LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{FlexExt, FlexSpacer, button, canvas, flex_col, flex_row, label, sized_box},
};

use crate::{
    app::{
        App,
        training::{
            CompareMode, DrillColors, DrillMode, DrillPhase, DrillSession, PaintCtx, Practice,
            RefPlacement,
        },
    },
    text::{self, training as copy},
};

use super::{
    BASE, ERROR_RED, FG, Icon, MUTED, SWATCH_BORDER, accent, hairline, hinted, panel_bg, raised_bg,
    recessed_bg, selected_bg, tinted,
};

pub(super) const STRIP_BTN_HEIGHT: f64 = 26.0;
const REF_HEADER_BTN_HEIGHT: f64 = 22.0;

pub(super) fn pill_chip(
    text: &'static str,
    active: bool,
    on_press: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text)
            .text_size(11.5)
            .color(if active { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        on_press,
    )
    .height(25.px())
    .padding(Padding::from_vh(0.px(), 10.px()))
    .background_color(if active { selected_bg() } else { recessed_bg() })
    .border(
        if active {
            accent().with_alpha(0.65)
        } else {
            hairline()
        },
        1.px(),
    )
    .corner_radius(6.px())
}

/// Uniform Reference pane header button: identical height, font size and 1 px
/// border across sibling controls so buttons never look mismatched.
fn ref_header_btn(
    text: &'static str,
    tinted_accent: bool,
    on_press: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text)
            .text_size(11.0)
            .color(if tinted_accent { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        on_press,
    )
    .height(REF_HEADER_BTN_HEIGHT.px())
    .padding(Padding::from_vh(0.px(), 8.px()))
    .background_color(if tinted_accent {
        selected_bg()
    } else {
        recessed_bg()
    })
    .border(
        if tinted_accent {
            accent().with_alpha(0.55)
        } else {
            hairline()
        },
        1.px(),
    )
    .corner_radius(5.px())
}

/// Full-width unified segmented track with equal-width options (matches Aglaia
/// settings & dock chrome instead of floating uneven pills).
pub(super) fn segmented<T>(
    items: Vec<(&'static str, T)>,
    current: T,
    on_select: impl Fn(&mut App, T) + Clone + Send + Sync + 'static,
) -> impl WidgetView<App>
where
    T: Copy + PartialEq + Send + Sync + 'static,
{
    let segments = items
        .into_iter()
        .map(|(text, value)| {
            let active = value == current;
            let cb = on_select.clone();
            button(
                label(text)
                    .text_size(11.5)
                    .color(if active { accent() } else { MUTED })
                    .line_break_mode(LineBreaking::Clip),
                move |a: &mut App| cb(a, value),
            )
            .height(23.px())
            .padding(Padding::from_vh(2.px(), 4.px()))
            .background_color(if active {
                selected_bg()
            } else {
                Color::TRANSPARENT
            })
            .border(
                if active {
                    accent().with_alpha(0.38)
                } else {
                    Color::TRANSPARENT
                },
                1.px(),
            )
            .corner_radius(5.px())
            .flex(1.)
        })
        .collect::<Vec<_>>();

    flex_row(segments)
        .gap(2.px())
        .padding(2.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px())
}

/// Elevated inspector card giving sidebar groups clean visual separation
/// without adding decorative clutter.
pub(super) fn section_card<V: WidgetView<App> + 'static>(
    title: &'static str,
    body: V,
) -> impl WidgetView<App> + use<V> {
    flex_col((
        flex_row((
            sized_box(label(""))
                .dims((2.px(), 10.px()))
                .background_color(accent().with_alpha(0.65))
                .corner_radius(1.px()),
            label(title)
                .text_size(10.5)
                .color(MUTED)
                .line_break_mode(LineBreaking::Clip),
        ))
        .gap(6.px()),
        body,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(6.px())
    .padding(8.px())
    .background_color(raised_bg())
    .border(hairline(), 1.px())
    .corner_radius(8.px())
}

pub(super) fn labeled_control<V: WidgetView<App> + 'static>(
    title: &'static str,
    control_view: V,
) -> impl WidgetView<App> + use<V> {
    flex_col((
        label(title)
            .text_size(11.0)
            .color(MUTED)
            .line_break_mode(LineBreaking::Clip),
        control_view,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(3.px())
}

/// Full-width boolean row with a compact right-aligned toggle switch.
pub(super) fn switch_row(
    title: &'static str,
    checked: bool,
    on_toggle: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let knob = sized_box(label(""))
        .dims(12.px())
        .corner_radius(6.px())
        .background_color(if checked { BASE } else { MUTED });
    let track = flex_row((
        checked.then_some(FlexSpacer::Flex(1.)),
        knob,
        (!checked).then_some(FlexSpacer::Flex(1.)),
    ))
    .padding(2.px())
    .dims((28.px(), 16.px()))
    .background_color(if checked { accent() } else { recessed_bg() })
    .border(if checked { accent() } else { hairline() }, 1.px())
    .corner_radius(8.px());

    button(
        flex_row((
            label(title)
                .text_size(12.0)
                .color(if checked { FG } else { MUTED })
                .line_break_mode(LineBreaking::Clip)
                .flex(1.),
            track,
        ))
        .gap(8.px()),
        on_toggle,
    )
    .height(24.px())
    .padding(Padding::from_vh(2.px(), 4.px()))
    .background_color(Color::TRANSPARENT)
    .border_width(0.px())
    .corner_radius(6.px())
}

/// Explicit timer controls: timed drills start armed (`Start`), show live
/// `Pause` (and `Draw now` during Study) while running, and offer `Resume` +
/// `Reset` when paused mid-way.
pub(super) fn timer_controls(session: &DrillSession) -> Option<impl WidgetView<App> + use<>> {
    if !session.is_timed() {
        return None;
    }
    let time = session.formatted_time();
    let armed = session.is_armed();
    let studying = matches!(session.phase, DrillPhase::Study { .. });
    let urgent = !session.paused && session.urgent_timer();

    let (caption, glyph, fg_col, bg_col, border_col, tip_title, tip_detail) = if armed {
        (
            text::fmt(copy::TIMER_START, &[("time", time.as_str())]),
            Icon::Play,
            accent(),
            selected_bg(),
            accent().with_alpha(0.65),
            copy::TIMER_START_TITLE,
            copy::TIMER_START_DETAIL,
        )
    } else if session.paused {
        (
            text::fmt(copy::TIMER_RESUME, &[("time", time.as_str())]),
            Icon::Play,
            accent(),
            selected_bg(),
            accent().with_alpha(0.65),
            copy::TIMER_RESUME_TITLE,
            copy::TIMER_TOGGLE_DETAIL,
        )
    } else if studying {
        (
            text::fmt(copy::PHASE_STUDY, &[("time", time.as_str())]),
            Icon::Pause,
            if urgent { ERROR_RED } else { accent() },
            if urgent {
                ERROR_RED.with_alpha(0.16)
            } else {
                selected_bg()
            },
            if urgent {
                ERROR_RED.with_alpha(0.75)
            } else {
                accent().with_alpha(0.6)
            },
            copy::TIMER_PAUSE_TITLE,
            copy::TIMER_TOGGLE_DETAIL,
        )
    } else {
        (
            text::fmt(copy::PHASE_DRAW, &[("time", time.as_str())]),
            Icon::Pause,
            if urgent { ERROR_RED } else { FG },
            if urgent {
                ERROR_RED.with_alpha(0.16)
            } else {
                raised_bg()
            },
            if urgent {
                ERROR_RED.with_alpha(0.75)
            } else {
                hairline()
            },
            copy::TIMER_PAUSE_TITLE,
            copy::TIMER_TOGGLE_DETAIL,
        )
    };

    let main_btn = hinted(
        button(
            flex_row((
                sized_box(tinted(glyph, tip_title, fg_col)).dims(12.px()),
                label(caption)
                    .text_size(11.5)
                    .color(fg_col)
                    .line_break_mode(LineBreaking::Clip),
            ))
            .gap(5.px()),
            |a: &mut App| {
                if let Some(p) = &mut a.training.practice {
                    p.session.toggle_pause();
                    a.mark_chrome_dirty();
                }
            },
        )
        .height(STRIP_BTN_HEIGHT.px())
        .padding(Padding::from_vh(0.px(), 10.px()))
        .background_color(bg_col)
        .border(border_col, 1.px())
        .corner_radius(6.px()),
        tip_title,
        tip_detail,
    );

    let secondary_btn = if !armed && session.paused {
        Some(
            hinted(
                button(
                    label(copy::TIMER_RESET)
                        .text_size(11.5)
                        .color(MUTED)
                        .line_break_mode(LineBreaking::Clip),
                    |a: &mut App| {
                        if let Some(p) = &mut a.training.practice {
                            p.session.reset_timer();
                            p.bump_overlay();
                            a.mark_chrome_dirty();
                        }
                    },
                )
                .height(STRIP_BTN_HEIGHT.px())
                .padding(Padding::from_vh(0.px(), 9.px()))
                .background_color(recessed_bg())
                .border(hairline(), 1.px())
                .corner_radius(6.px()),
                copy::TIMER_RESET,
                copy::TIMER_RESET_DETAIL,
            )
            .boxed(),
        )
    } else if studying {
        Some(
            button(
                label(copy::STUDY_SKIP_SHORT)
                    .text_size(11.5)
                    .color(FG)
                    .line_break_mode(LineBreaking::Clip),
                |a: &mut App| {
                    if let Some(p) = &mut a.training.practice {
                        p.session.skip_study();
                        p.bump_overlay();
                        a.mark_chrome_dirty();
                    }
                },
            )
            .height(STRIP_BTN_HEIGHT.px())
            .padding(Padding::from_vh(0.px(), 9.px()))
            .background_color(recessed_bg())
            .border(hairline(), 1.px())
            .corner_radius(6.px())
            .boxed(),
        )
    } else {
        None
    };

    Some(flex_row((main_btn, secondary_btn)).gap(5.px()))
}

pub(super) fn swatch_strip(
    swatches: &'static [[u8; 4]],
    active_ink: [u8; 4],
) -> impl WidgetView<App> + use<> {
    let items = swatches
        .iter()
        .map(|&rgba| {
            let selected = active_ink[..3] == rgba[..3];
            let col = Color::from_rgb8(rgba[0], rgba[1], rgba[2]);
            button(
                sized_box(label("")).dims((18.px(), 20.px())),
                move |a: &mut App| {
                    if let Some(p) = &mut a.training.practice {
                        p.editor.session.brush.ink = rgba;
                        p.editor.session.tool = crate::editor::Tool::Brush;
                        a.mark_chrome_dirty();
                    }
                },
            )
            .height(24.px())
            .padding(0.px())
            .background_color(col)
            .border(
                if selected { accent() } else { SWATCH_BORDER },
                if selected { 2.px() } else { 1.px() },
            )
            .corner_radius(6.px())
            .flex(1.)
        })
        .collect::<Vec<_>>();
    flex_row(items)
        .gap(5.px())
        .padding(4.px())
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px())
}

pub(super) fn ref_canvas(
    p: &Practice,
    show_solution_side: bool,
    stroke_width: f64,
) -> impl WidgetView<App> + use<> {
    let key = (
        p.overlay_epoch,
        p.session.seed,
        show_solution_side,
        stroke_width.to_bits(),
        accent(),
        hairline(),
    );
    memoize(key, |&(_, _, show_solution_side, sw_bits, acc, line)| {
        let sw = f64::from_bits(sw_bits);
        canvas(move |app: &mut App, _, scene, size| {
            let Some(p) = &app.training.practice else {
                return;
            };
            let mut painter = Painter::new(scene);
            let rect = size.to_rect();
            painter.push_fill_clip(rect);
            painter.fill_rect(rect, BASE);
            let ctx = PaintCtx {
                rect,
                stroke_width: sw,
                colors: DrillColors {
                    fg: FG,
                    accent: acc,
                    surface: BASE,
                    hairline: line,
                },
                on_paper: false,
            };
            if show_solution_side {
                p.drill.paint_solution(&mut painter, ctx, p.session.compare);
            } else {
                p.drill.paint_reference(&mut painter, ctx, 0.96);
            }
            painter.pop_clip();
        })
        .alt_text(copy::REF_ALT)
    })
}

fn ref_placeholder(
    title: &'static str,
    hint: &'static str,
    action: impl WidgetView<App> + 'static,
) -> impl WidgetView<App> {
    flex_col((
        FlexSpacer::Flex(1.),
        label(title)
            .text_size(12.0)
            .color(FG)
            .line_break_mode(LineBreaking::WordWrap),
        label(hint)
            .text_size(11.0)
            .color(MUTED)
            .line_break_mode(LineBreaking::WordWrap),
        FlexSpacer::Fixed(4.px()),
        action,
        FlexSpacer::Flex(1.),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Center)
    .gap(4.px())
    .padding(12.px())
    .background_color(BASE)
}

/// Fixed-height Reference / Side-by-Side Compare pane at the top of the
/// Training sidebar. Always remains mounted at `ref_height` across Copy,
/// Memory, Solve and On-canvas states so controls below never jump vertically.
pub(super) fn sidebar_ref_pane(p: &Practice, ref_height: f64) -> impl WidgetView<App> + use<> {
    let show_solution_side =
        p.session.show_solution() && p.session.compare.mode == CompareMode::SideBySide;
    let solve_mode = p.session.mode == DrillMode::Solve;
    let peeking = p.session.is_peeking();
    let show_ref = p.session.show_reference();
    let on_canvas = p.session.placement == RefPlacement::OnCanvas;
    let can_pin_canvas = !show_solution_side && !solve_mode;

    let viewport = if show_solution_side {
        hinted(
            button(
                sized_box(ref_canvas(p, true, 1.45)).dims((Dim::Stretch, Dim::Stretch)),
                |a: &mut App| {
                    a.overlay = crate::app::Overlay::PracticeRef;
                    a.mark_chrome_dirty();
                },
            )
            .dims((Dim::Stretch, Dim::Stretch))
            .padding(0.px())
            .background_color(BASE)
            .border_width(0.px())
            .corner_radius(0.px()),
            copy::PHASE_COMPARE,
            copy::REF_ENLARGE_DETAIL,
        )
        .boxed()
    } else if solve_mode {
        ref_placeholder(
            copy::REF_SOLVE_TITLE,
            copy::REF_SOLVE_HINT,
            pill_chip(copy::COMPARE, false, App::toggle_practice_compare),
        )
        .boxed()
    } else if !show_ref {
        ref_placeholder(
            copy::REF_HIDDEN,
            copy::REF_CLICK_PEEK,
            pill_chip(copy::PEEK, false, |a: &mut App| {
                if let Some(p) = &mut a.training.practice {
                    p.session.peek = true;
                    p.bump_overlay();
                    a.mark_chrome_dirty();
                }
            }),
        )
        .boxed()
    } else if on_canvas {
        ref_placeholder(
            copy::REF_ON_CANVAS_TITLE,
            copy::REF_ON_CANVAS_HINT,
            pill_chip(copy::REF_PIN_SIDEBAR, false, |a: &mut App| {
                if let Some(p) = &mut a.training.practice {
                    p.session.placement = RefPlacement::Sidebar;
                    p.bump_overlay();
                    a.mark_chrome_dirty();
                }
            }),
        )
        .boxed()
    } else {
        hinted(
            button(
                sized_box(ref_canvas(p, false, 1.45)).dims((Dim::Stretch, Dim::Stretch)),
                |a: &mut App| {
                    a.overlay = crate::app::Overlay::PracticeRef;
                    a.mark_chrome_dirty();
                },
            )
            .dims((Dim::Stretch, Dim::Stretch))
            .padding(0.px())
            .background_color(BASE)
            .border_width(0.px())
            .corner_radius(0.px()),
            copy::PLACEMENT_LABEL,
            copy::REF_ENLARGE_DETAIL,
        )
        .boxed()
    };

    let title = if show_solution_side {
        copy::PHASE_COMPARE
    } else if peeking {
        copy::PEEKING_LABEL
    } else {
        copy::PLACEMENT_LABEL
    };
    let accented = show_solution_side || peeking;

    let action_btn = if peeking {
        Some(
            ref_header_btn(copy::PEEK_HIDE, true, |a: &mut App| {
                if let Some(p) = &mut a.training.practice {
                    p.session.dismiss_peek();
                    p.bump_overlay();
                    a.mark_chrome_dirty();
                }
            })
            .boxed(),
        )
    } else if can_pin_canvas {
        Some(
            hinted(
                ref_header_btn(
                    if on_canvas {
                        copy::REF_PIN_SIDEBAR
                    } else {
                        copy::REF_PIN_CANVAS
                    },
                    on_canvas,
                    |a: &mut App| {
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
                ),
                copy::REF_ON_CANVAS,
                copy::REF_PIN_DETAIL,
            )
            .boxed(),
        )
    } else {
        None
    };

    let header = flex_row((
        label(title)
            .text_size(11.5)
            .color(if accented { accent() } else { FG }),
        label(p.session.seed_hex()).text_size(10.5).color(MUTED),
        FlexSpacer::Flex(1.),
        action_btn,
        ref_header_btn(copy::REROLL, true, App::reroll_practice),
    ))
    .gap(5.px())
    .padding(Padding::from_vh(6.px(), 10.px()))
    .background_color(panel_bg());

    flex_col((
        header,
        sized_box(label(""))
            .height(1.px())
            .background_color(hairline()),
        sized_box(viewport).dims((Dim::Stretch, Dim::Fixed(ref_height.px()))),
        sized_box(label(""))
            .height(1.px())
            .background_color(hairline()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(0.px())
}

pub(super) fn drill_thumb(kind: crate::app::training::DrillKind) -> impl WidgetView<App> + use<> {
    memoize((kind, accent(), hairline()), |&(kind, acc, line)| {
        canvas(move |_: &mut App, _, scene, size| {
            let mut painter = Painter::new(scene);
            let rect = size.to_rect();
            painter.push_fill_clip(rect);
            painter.fill_rect(rect, BASE);
            let ctx = PaintCtx {
                rect,
                stroke_width: 1.35,
                colors: DrillColors {
                    fg: FG,
                    accent: acc,
                    surface: BASE,
                    hairline: line,
                },
                on_paper: false,
            };
            kind.paint_thumb(&mut painter, ctx);
            painter.pop_clip();
        })
        .alt_text(kind.spec().title)
    })
}
