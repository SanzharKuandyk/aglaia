//! Non-modal floating Finish & Color panel anchored beside the dock.
//! Previews HSV, Tone Curve, Gaussian Blur and Gradient Map live on the canvas.

use xilem::{
    Color, WidgetView,
    kurbo::{BezPath, Line, Point, Rect, Stroke},
    masonry::{
        imaging::Painter,
        layout::AsUnit,
        properties::{LineBreaking, Padding, types::CrossAxisAlignment},
    },
    style::Style,
    view::{FlexExt, FlexSpacer, button, canvas, flex_col, flex_row, label, sized_box},
};

use crate::{
    app::{
        App,
        widgets::slide::{Offset, Slide},
    },
    editor::{CurveParams, FinishDraft, FinishMode, GradientPreset},
};

use super::super::{
    FG, MUTED, accent, floating_bg, floating_shadow, hairline, hinted, raised_bg, recessed_bg,
    scrub, selected_bg,
};
use super::locked;

const PANEL_WIDTH: f64 = 258.;

fn mode_chip(
    key: &'static str,
    text: &'static str,
    active: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        flex_row((
            label(key)
                .text_size(9.5)
                .color(if active { accent() } else { MUTED })
                .line_break_mode(LineBreaking::Clip),
            label(text)
                .text_size(11.)
                .color(if active { accent() } else { FG })
                .line_break_mode(LineBreaking::Clip),
        ))
        .gap(3.px()),
        move |a: &mut App| {
            if !locked(a) {
                click(a)
            }
        },
    )
    .height(26.px())
    .padding(Padding::from_vh(2.px(), 5.px()))
    .background_color(if active { selected_bg() } else { recessed_bg() })
    .border(if active { accent() } else { hairline() }, 1.px())
    .corner_radius(6.px())
}

fn chip(
    text: &'static str,
    active: bool,
    click: impl Fn(&mut App) + Send + Sync + 'static,
) -> impl WidgetView<App> {
    button(
        label(text)
            .text_size(11.5)
            .color(if active { accent() } else { FG })
            .line_break_mode(LineBreaking::Clip),
        move |a: &mut App| {
            if !locked(a) {
                click(a)
            }
        },
    )
    .height(26.px())
    .padding(Padding::from_vh(2.px(), 6.px()))
    .background_color(if active { selected_bg() } else { recessed_bg() })
    .border(if active { accent() } else { hairline() }, 1.px())
    .corner_radius(6.px())
}

fn curve_graph(curve: CurveParams) -> impl WidgetView<App> + use<> {
    let line_color = accent();
    let grid = hairline();
    sized_box(
        canvas(move |_: &mut App, _, scene, size| {
            let mut painter = Painter::new(scene);
            let rect = size.to_rect();
            painter.fill_rect(rect, recessed_bg());
            let thin = Stroke::new(1.);
            for q in [0.25, 0.5, 0.75] {
                let x = rect.width() * q;
                let y = rect.height() * q;
                painter
                    .stroke(Line::new((x, 0.), (x, rect.height())), &thin, grid)
                    .draw();
                painter
                    .stroke(Line::new((0., y), (rect.width(), y)), &thin, grid)
                    .draw();
            }
            painter
                .stroke(
                    Line::new((0., rect.height()), (rect.width(), 0.)),
                    &thin,
                    Color::from_rgba8(160, 172, 188, 65),
                )
                .draw();
            let mut path = BezPath::new();
            const SAMPLES: usize = 36;
            for i in 0..=SAMPLES {
                let t = i as f64 / SAMPLES as f64;
                let y = curve.evaluate(t);
                let pt = Point::new(t * rect.width(), (1. - y) * rect.height());
                if i == 0 {
                    path.move_to(pt);
                } else {
                    path.line_to(pt);
                }
            }
            painter.stroke(&path, &Stroke::new(2.0), line_color).draw();
        })
        .alt_text("Tone curve preview"),
    )
    .height(84.px())
    .border(hairline(), 1.px())
    .corner_radius(6.px())
}

fn gradient_bar(stops: [[u8; 3]; 4]) -> impl WidgetView<App> + use<> {
    sized_box(
        canvas(move |_: &mut App, _, scene, size| {
            let mut painter = Painter::new(scene);
            let steps = 48usize;
            let step_w = size.width / steps as f64;
            for i in 0..steps {
                let pos = (i as f64 + 0.5) / steps as f64 * 3.;
                let seg = (pos.floor() as usize).min(2);
                let t = (pos - seg as f64).clamp(0., 1.);
                let a = stops[seg];
                let b = stops[seg + 1];
                let r = (f64::from(a[0]) * (1. - t) + f64::from(b[0]) * t).round() as u8;
                let g = (f64::from(a[1]) * (1. - t) + f64::from(b[1]) * t).round() as u8;
                let bl = (f64::from(a[2]) * (1. - t) + f64::from(b[2]) * t).round() as u8;
                let x = i as f64 * step_w;
                painter.fill_rect(
                    Rect::new(x, 0., (x + step_w + 0.6).min(size.width), size.height),
                    Color::from_rgb8(r, g, bl),
                );
            }
        })
        .alt_text("Gradient map ramp"),
    )
    .height(20.px())
    .border(hairline(), 1.px())
    .corner_radius(5.px())
}

fn body(app: &App, draft: &FinishDraft) -> impl WidgetView<App> + use<> {
    match draft.mode {
        FinishMode::Color => {
            let hsv = draft.hsv;
            flex_col((
                scrub("Hue", (hsv.hue + 180) as u32, 0..=360, "°", |a, v| {
                    a.drawing_editor()
                        .session
                        .update_finish_scrub(1, |d| d.hsv.hue = v as i16 - 180);
                })
                .signed_offset(-180)
                .height(24.px()),
                scrub(
                    "Sat",
                    (i32::from(hsv.saturation) + 100) as u32,
                    0..=200,
                    "%",
                    |a, v| {
                        a.drawing_editor()
                            .session
                            .update_finish_scrub(2, |d| d.hsv.saturation = (v as i32 - 100) as i8);
                    },
                )
                .signed_offset(-100)
                .height(24.px()),
                scrub(
                    "Light",
                    (i32::from(hsv.lightness) + 100) as u32,
                    0..=200,
                    "%",
                    |a, v| {
                        a.drawing_editor()
                            .session
                            .update_finish_scrub(3, |d| d.hsv.lightness = (v as i32 - 100) as i8);
                    },
                )
                .signed_offset(-100)
                .height(24.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(6.px())
            .boxed()
        }
        FinishMode::Curve => {
            let curve = draft.curve;
            flex_col((
                curve_graph(curve),
                flex_row((
                    hinted(
                        chip("S-Curve", false, |a| {
                            a.drawing_editor().session.update_finish(|d| {
                                d.curve = CurveParams {
                                    shadows: -16,
                                    midtones: 4,
                                    highlights: 16,
                                    split_tone: 0,
                                };
                            });
                        }),
                        "S-Curve",
                        "Deepen shadows and lift highlights for punchy contrast",
                    )
                    .flex(1.),
                    hinted(
                        chip("Cool Day", false, |a| {
                            a.drawing_editor().session.update_finish(|d| {
                                d.curve = CurveParams {
                                    shadows: -12,
                                    midtones: 4,
                                    highlights: 14,
                                    split_tone: 28,
                                };
                            });
                        }),
                        "Cool Day",
                        "Anime daylight grading — cool highlights, warm shadows",
                    )
                    .flex(1.),
                    hinted(
                        chip("Warm", false, |a| {
                            a.drawing_editor().session.update_finish(|d| {
                                d.curve = CurveParams {
                                    shadows: -10,
                                    midtones: 6,
                                    highlights: 12,
                                    split_tone: -28,
                                };
                            });
                        }),
                        "Warm Light",
                        "Golden highlights with cool violet shadows",
                    )
                    .flex(1.),
                ))
                .gap(4.px()),
                scrub(
                    "Shadows",
                    (i32::from(curve.shadows) + 50) as u32,
                    0..=100,
                    "",
                    |a, v| {
                        a.drawing_editor()
                            .session
                            .update_finish_scrub(4, |d| d.curve.shadows = (v as i32 - 50) as i8);
                    },
                )
                .signed_offset(-50)
                .height(22.px()),
                scrub(
                    "Midtones",
                    (i32::from(curve.midtones) + 50) as u32,
                    0..=100,
                    "",
                    |a, v| {
                        a.drawing_editor()
                            .session
                            .update_finish_scrub(5, |d| d.curve.midtones = (v as i32 - 50) as i8);
                    },
                )
                .signed_offset(-50)
                .height(22.px()),
                scrub(
                    "Lights",
                    (i32::from(curve.highlights) + 50) as u32,
                    0..=100,
                    "",
                    |a, v| {
                        a.drawing_editor()
                            .session
                            .update_finish_scrub(6, |d| d.curve.highlights = (v as i32 - 50) as i8);
                    },
                )
                .signed_offset(-50)
                .height(22.px()),
                scrub(
                    "Split",
                    (i32::from(curve.split_tone) + 50) as u32,
                    0..=100,
                    "",
                    |a, v| {
                        a.drawing_editor()
                            .session
                            .update_finish_scrub(7, |d| d.curve.split_tone = (v as i32 - 50) as i8);
                    },
                )
                .signed_offset(-50)
                .height(22.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(5.px())
            .boxed()
        }
        FinishMode::Blur => flex_col((
            scrub(
                "Radius",
                u32::from(draft.blur_radius),
                0..=24,
                " px",
                |a, v| {
                    a.drawing_editor()
                        .session
                        .update_finish_scrub(8, |d| d.blur_radius = v as u8);
                },
            )
            .height(24.px()),
            label("Tip: duplicate a glow layer, blur it, and set Add (Glow) or Screen.")
                .text_size(11.)
                .color(MUTED),
        ))
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .gap(6.px())
        .boxed(),
        FinishMode::Gradient => {
            let g = draft.gradient;
            let stops = g.preset.stops(app.active_editor().session.brush.ink);
            let make_row = |slice: &[(GradientPreset, &'static str)]| {
                let items = slice
                    .iter()
                    .map(|&(preset, name)| {
                        chip(name, g.preset == preset, move |a| {
                            a.drawing_editor().session.update_finish(|d| {
                                d.gradient.preset = preset;
                                if d.gradient.strength == 0 {
                                    d.gradient.strength = 100;
                                }
                            });
                        })
                        .flex(1.)
                    })
                    .collect::<Vec<_>>();
                flex_row(items).gap(4.px())
            };
            flex_col((
                gradient_bar(stops),
                make_row(&GradientPreset::ALL[..3]),
                make_row(&GradientPreset::ALL[3..]),
                scrub("Strength", u32::from(g.strength), 0..=100, "%", |a, v| {
                    a.drawing_editor()
                        .session
                        .update_finish_scrub(9, |d| d.gradient.strength = v as u8);
                })
                .height(24.px()),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(5.px())
            .boxed()
        }
    }
}

pub(super) fn panel(app: &App) -> Option<impl WidgetView<App> + use<>> {
    let draft = app.active_editor().session.finish_draft()?;
    let mode = draft.mode;
    let modes = [
        (
            FinishMode::Color,
            "1",
            "Color",
            "1 · Shift Hue, Saturation & Lightness",
        ),
        (
            FinishMode::Curve,
            "2",
            "Curve",
            "2 · Tone curve & cool/warm split",
        ),
        (
            FinishMode::Blur,
            "3",
            "Blur",
            "3 · Gaussian blur for bloom & bounce",
        ),
        (
            FinishMode::Gradient,
            "4",
            "Map",
            "4 · Recolor values with a gradient ramp",
        ),
    ];
    let tabs = flex_row(
        modes
            .into_iter()
            .map(|(m, key, name, tip)| {
                hinted(
                    mode_chip(key, name, mode == m, move |a| {
                        a.drawing_editor().session.update_finish(|d| d.mode = m);
                    }),
                    name,
                    tip,
                )
                .flex(1.)
            })
            .collect::<Vec<_>>(),
    )
    .gap(4.px());

    let rule = || {
        sized_box(label(""))
            .height(1.px())
            .background_color(hairline())
    };
    let footer_btn = |text: &'static str,
                      key: &'static str,
                      fg: Color,
                      bg: Color,
                      border: Color,
                      click: fn(&mut App)| {
        let key_color = if border == accent() {
            accent().with_alpha(0.72)
        } else {
            MUTED
        };
        button(
            flex_row((
                label(text)
                    .text_size(11.5)
                    .color(fg)
                    .line_break_mode(LineBreaking::Clip),
                label(key)
                    .text_size(9.5)
                    .color(key_color)
                    .line_break_mode(LineBreaking::Clip),
            ))
            .gap(4.px()),
            click,
        )
        .height(26.px())
        .padding(Padding::from_vh(2.px(), 7.px()))
        .background_color(bg)
        .border(border, 1.px())
        .corner_radius(6.px())
    };
    let footer = flex_row((
        hinted(
            footer_btn("Reset", "R", MUTED, raised_bg(), hairline(), |a| {
                a.drawing_editor().session.reset_finish();
            }),
            "Reset finish",
            "R · Reset active Finish adjustments",
        ),
        FlexSpacer::Flex(1.),
        hinted(
            footer_btn("Cancel", "Q", FG, raised_bg(), hairline(), |a| {
                a.drawing_editor().session.cancel_finish();
            }),
            "Cancel finish",
            "Q or Esc · Discard Finish preview",
        ),
        hinted(
            footer_btn("Apply", "A", accent(), selected_bg(), accent(), |a| {
                a.drawing_editor().session.commit_finish();
            }),
            "Apply finish",
            "A or Enter · Commit Finish adjustment to layer",
        ),
    ))
    .gap(5.px());

    let card = flex_col((
        flex_row((
            label("Finish").text_size(12.5).color(FG),
            FlexSpacer::Flex(1.),
            label(app.active_editor().session.current_layer().name.clone())
                .text_size(11.)
                .color(MUTED)
                .line_break_mode(LineBreaking::Clip),
        ))
        .gap(6.px()),
        tabs,
        rule(),
        body(app, draft),
        rule(),
        footer,
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(7.px())
    .width(PANEL_WIDTH.px())
    .padding(10.px())
    .background_color(floating_bg())
    .border(hairline(), 1.px())
    .corner_radius(10.px())
    .box_shadow(floating_shadow());

    Some(Slide(card, Offset::Enter))
}
