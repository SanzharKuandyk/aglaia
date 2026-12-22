//! Shared reusable training UI components aligned with Aglaia's native dock
//! and settings controls: unified segmented tracks, right-aligned switches,
//! timer pills, swatch strips and compact flush reference panes.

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

const RAIL_BTN_SIZE: f64 = 32.0;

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
    .padding(Padding::from_vh(3.px(), 9.px()))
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
            .border_width(0.px())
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

pub(super) fn phase_timer_pill(session: &DrillSession) -> Option<impl WidgetView<App> + use<>> {
    let time = session.formatted_time();
    let (caption, fg_col, bg_col, border_col) = match session.phase {
        DrillPhase::Study { .. } => {
            let text = if session.paused {
                text::fmt(copy::PHASE_PAUSED, &[("time", time.as_str())])
            } else {
                text::fmt(copy::PHASE_STUDY, &[("time", time.as_str())])
            };
            let urgent = session.urgent_timer();
            (
                text,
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
            )
        }
        DrillPhase::Draw {
            remaining_ms: Some(_),
        } => {
            let text = if session.paused {
                text::fmt(copy::PHASE_PAUSED, &[("time", time.as_str())])
            } else {
                text::fmt(copy::PHASE_DRAW, &[("time", time.as_str())])
            };
            let urgent = session.urgent_timer();
            (
                text,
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
            )
        }
        DrillPhase::Draw { remaining_ms: None } | DrillPhase::Compare => return None,
    };

    Some(
        button(
            label(caption)
                .text_size(11.5)
                .color(fg_col)
                .line_break_mode(LineBreaking::Clip),
            |a: &mut App| {
                if let Some(p) = &mut a.practice {
                    p.session.toggle_pause();
                    a.mark_chrome_dirty();
                }
            },
        )
        .height(26.px())
        .padding(Padding::from_vh(3.px(), 9.px()))
        .background_color(bg_col)
        .border(border_col, 1.px())
        .corner_radius(6.px()),
    )
}

pub(super) fn rail_btn(
    glyph: Icon,
    title: &'static str,
    detail: &'static str,
    active: bool,
    accented: bool,
    on_press: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    let tint = if active || accented { accent() } else { FG };
    let bg = if active {
        selected_bg()
    } else if accented {
        accent().with_alpha(0.14)
    } else {
        Color::TRANSPARENT
    };
    let border = if active {
        accent().with_alpha(0.65)
    } else if accented {
        accent().with_alpha(0.42)
    } else {
        Color::TRANSPARENT
    };
    hinted(
        button(
            sized_box(tinted(glyph, title, tint)).dims(16.px()),
            on_press,
        )
        .dims(RAIL_BTN_SIZE.px())
        .padding(6.px())
        .background_color(bg)
        .border(border, 1.px())
        .corner_radius(7.px()),
        title,
        detail,
    )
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
            button(sized_box(label("")).dims(18.px()), move |a: &mut App| {
                if let Some(p) = &mut a.practice {
                    p.editor.session.brush.ink = rgba;
                    p.editor.session.tool = crate::editor::Tool::Brush;
                    a.mark_chrome_dirty();
                }
            })
            .dims(24.px())
            .padding(0.px())
            .background_color(col)
            .border(
                if selected { accent() } else { SWATCH_BORDER },
                if selected { 2.px() } else { 1.px() },
            )
            .corner_radius(6.px())
        })
        .collect::<Vec<_>>();
    flex_col(items)
        .cross_axis_alignment(CrossAxisAlignment::Center)
        .gap(4.px())
        .padding(Padding::from_vh(5.px(), 3.px()))
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(7.px())
}

pub(super) fn sidebar_shows_ref(p: &Practice) -> bool {
    let side_compare =
        p.session.show_solution() && p.session.compare.mode == CompareMode::SideBySide;
    side_compare
        || (p.session.mode != DrillMode::Solve && p.session.placement == RefPlacement::Sidebar)
}

pub(super) fn sidebar_header(
    title: &'static str,
    accented: bool,
    seed: String,
) -> impl WidgetView<App> + use<> {
    flex_row((
        label(title)
            .text_size(11.5)
            .color(if accented { accent() } else { FG }),
        label(seed).text_size(10.5).color(MUTED),
        FlexSpacer::Flex(1.),
        button(
            label(copy::REROLL)
                .text_size(11.0)
                .color(FG)
                .line_break_mode(LineBreaking::Clip),
            App::reroll_practice,
        )
        .height(22.px())
        .padding(Padding::from_vh(2.px(), 8.px()))
        .background_color(recessed_bg())
        .border(hairline(), 1.px())
        .corner_radius(5.px()),
    ))
    .gap(6.px())
    .padding(Padding::from_vh(6.px(), 10.px()))
    .background_color(panel_bg())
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
            let Some(p) = &app.practice else {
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

/// Compact square-proportioned Reference / Side-by-Side Compare pane at the top
/// of the flush right sidebar, sized responsively so controls below fit cleanly.
/// Clicking the preview opens a larger lightbox modal for closer inspection.
pub(super) fn sidebar_ref_pane(p: &Practice, ref_height: f64) -> impl WidgetView<App> + use<> {
    let show_solution_side =
        p.session.show_solution() && p.session.compare.mode == CompareMode::SideBySide;
    let show_ref = p.session.show_reference();

    let viewport = if show_solution_side || show_ref {
        hinted(
            button(
                sized_box(ref_canvas(p, show_solution_side, 1.4))
                    .dims((Dim::Stretch, Dim::Stretch)),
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
    } else {
        flex_col((
            FlexSpacer::Flex(1.),
            label(copy::REF_HIDDEN)
                .text_size(12.0)
                .color(FG)
                .line_break_mode(LineBreaking::WordWrap),
            label(copy::REF_CLICK_PEEK)
                .text_size(11.0)
                .color(MUTED)
                .line_break_mode(LineBreaking::WordWrap),
            FlexSpacer::Fixed(4.px()),
            pill_chip(copy::PEEK, false, |a: &mut App| {
                if let Some(p) = &mut a.practice {
                    p.session.peek = !p.session.peek;
                    p.bump_overlay();
                    a.mark_chrome_dirty();
                }
            }),
            FlexSpacer::Flex(1.),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Center)
        .gap(4.px())
        .padding(12.px())
        .background_color(BASE)
        .boxed()
    };

    let header = sidebar_header(
        if show_solution_side {
            copy::PHASE_COMPARE
        } else {
            copy::PLACEMENT_LABEL
        },
        show_solution_side,
        p.session.seed_hex(),
    );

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
