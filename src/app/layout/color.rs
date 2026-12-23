//! The picker's working hue survives black and gray, where RGB has no hue.
use std::f32::consts::TAU as TAU_F32;
use std::f64::consts::{SQRT_2, TAU};
use std::time::Instant;

use xilem::{
    kurbo::{Circle, Point, Rect, Stroke, Vec2},
    masonry::imaging::Painter,
    peniko::Gradient,
    view::{canvas, text_input},
};

use crate::{
    app::{
        HexEditTarget,
        widgets::{PointerAreaAction, PointerAreaView},
    },
    text::{color as copy, mixer},
};

use super::*;

const PICKER_HEADER: f64 = 27.;
const PICKER_GAP: f64 = 5.;
const SWATCH: f64 = 20.;
const HEX_NIBBLE_EXPAND: u8 = 0x11;
const MAX_DOCK_SWATCHES: usize = 7;
const SWATCH_GAP_MIN: f64 = 4.;
const SWATCH_GAP_MAX: f64 = 10.;
const SHOW_EDIT_HEX_MIN_WIDTH: f64 = 186.;
pub(super) const PICKER_CHROME: f64 = PICKER_HEADER + SWATCH + 2. * PICKER_GAP;

/// Choose black or white foreground ink with stronger contrast against `rgb`.
pub(super) fn contrast_ink([r, g, b]: [u8; 3]) -> Color {
    let [r, g, b] = [r, g, b].map(|channel| {
        let value = f64::from(channel) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    if 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

pub(super) fn format_hex_rgb([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Parse `#RRGGBB`, `RRGGBB`, `#RGB` or `RGB` hex strings into sRGB bytes.
pub(super) fn parse_hex_rgb(raw: &str) -> Option<[u8; 3]> {
    let hex = raw.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if !hex.is_ascii() {
        return None;
    }
    match hex.len() {
        6 => Some([
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        ]),
        3 => {
            let expand = |slice: &str| {
                let nibble = u8::from_str_radix(slice, 16).ok()?;
                Some(nibble * HEX_NIBBLE_EXPAND)
            };
            Some([
                expand(&hex[0..1])?,
                expand(&hex[1..2])?,
                expand(&hex[2..3])?,
            ])
        }
        _ => None,
    }
}

pub(super) fn begin_hex_edit(app: &mut App, target: HexEditTarget) {
    let [r, g, b, _] = match target {
        HexEditTarget::DockPrimary | HexEditTarget::MixerPrimary => {
            app.active_editor().session.brush.ink
        }
        HexEditTarget::MixerSecondary => app.color.secondary,
    };
    app.color.hex_edit = Some(target);
    app.color.hex_text = format_hex_rgb([r, g, b]);
    app.color.hex_error = false;
    app.color.hex_last_click = None;
}

pub(super) fn tap_hex_edit(app: &mut App, target: HexEditTarget) {
    let now = Instant::now();
    if let Some((prev, at)) = app.color.hex_last_click
        && prev == target
        && now.duration_since(at) <= DOUBLE_TAP_WINDOW
    {
        begin_hex_edit(app, target);
        return;
    }
    app.color.hex_last_click = Some((target, now));
}

pub(super) fn commit_hex_edit(app: &mut App) -> bool {
    let Some(target) = app.color.hex_edit else {
        return false;
    };
    let Some([r, g, b]) = parse_hex_rgb(&app.color.hex_text) else {
        app.color.hex_error = true;
        return false;
    };
    match target {
        HexEditTarget::DockPrimary | HexEditTarget::MixerPrimary => {
            let alpha = app.active_editor().session.brush.ink[3];
            app.drawing_editor().session.brush.ink = [r, g, b, alpha];
            let hsv = Hsv::from_ink(
                [r, g, b, alpha],
                app.color.last_hue,
                app.color.last_saturation,
            );
            app.color.last_hue = hsv.h;
            app.color.last_saturation = hsv.s;
        }
        HexEditTarget::MixerSecondary => {
            let alpha = app.color.secondary[3];
            app.color.secondary = [r, g, b, alpha];
        }
    }
    app.color.hex_edit = None;
    app.color.hex_error = false;
    true
}

pub(super) fn cancel_hex_edit(app: &mut App) {
    app.color.hex_edit = None;
    app.color.hex_error = false;
}

#[derive(Clone, Copy, PartialEq)]
struct Hsv {
    h: f64,
    s: f64,
    v: f64,
}

impl Hsv {
    fn from_ink([r, g, b, _]: [u8; 4], hue: f64, saturation: f64) -> Self {
        let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.);
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        let s = if v == 0. { saturation } else { d / v };
        let h = if d == 0. {
            hue
        } else if v == r {
            ((g - b) / d).rem_euclid(6.) / 6.
        } else if v == g {
            (2. + (b - r) / d) / 6.
        } else {
            (4. + (r - g) / d) / 6.
        };
        Self { h, s, v }
    }

    fn ink(self) -> [u8; 4] {
        let h = self.h * 6.;
        let c = self.s * self.v;
        let x = c * (1. - (h.rem_euclid(2.) - 1.).abs());
        let rgb = match h as u8 % 6 {
            0 => [c, x, 0.],
            1 => [x, c, 0.],
            2 => [0., c, x],
            3 => [0., x, c],
            4 => [x, 0., c],
            _ => [c, 0., x],
        };
        let [r, g, b] = rgb.map(|p| ((p + self.v - c) * 255.).round() as u8);
        [r, g, b, 255]
    }
}

fn hue(h: f64) -> Color {
    let [r, g, b, _] = Hsv { h, s: 1., v: 1. }.ink();
    Color::from_rgb8(r, g, b)
}

#[derive(Copy, Clone, PartialEq)]
struct Wheel {
    center: Point,
    radius: f64,
    square: Rect,
}

impl Wheel {
    const BAND: f64 = 15.;
    const HIT_RADIUS: f64 = 10.;
    const CORNER_CLEARANCE: f64 = 2.;

    fn new(width: f64, height: f64) -> Self {
        let center = Point::new(width / 2., height / 2.);
        let radius = width.min(height) / 2. - (Self::BAND / 2.).ceil();
        // Keep the square clear of the hue band, including its hit margin.
        let inner_radius = radius - Self::HIT_RADIUS - Self::CORNER_CLEARANCE;
        let side = (inner_radius * SQRT_2).floor();
        Self {
            center,
            radius,
            square: Rect::from_center_size(center, (side, side)),
        }
    }

    fn draw(self, value: Hsv) -> impl WidgetView<App> {
        xilem::core::memoize((self, value), |&(wheel, value)| {
            canvas(move |_: &mut App, _, scene, _| {
                let Self {
                    center,
                    radius,
                    square,
                } = wheel;
                let mut painter = Painter::new(scene);
                let stops = std::array::from_fn::<_, 7, _>(|i| {
                    let t = i as f64 / 6.;
                    (t as f32, hue(t))
                });
                let rainbow = Gradient::new_sweep(center, 0., TAU_F32).with_stops(stops);
                painter
                    .stroke(
                        Circle::new(center, radius),
                        &Stroke::new(Self::BAND),
                        &rainbow,
                    )
                    .draw();
                let rect = square.to_rounded_rect(4.);
                let saturation = Gradient::new_linear(square.origin(), (square.x1, square.y0))
                    .with_stops([(0., Color::WHITE), (1., hue(value.h))]);
                let shadow = Gradient::new_linear(square.origin(), (square.x0, square.y1))
                    .with_stops([(0., Color::TRANSPARENT), (1., Color::BLACK)]);
                painter.fill(rect, &saturation).draw();
                painter.fill(rect, &shadow).draw();
                let hue_point = center + Vec2::from_angle(value.h * TAU) * radius;
                let sv_point =
                    square.origin() + (square.width() * value.s, square.height() * (1. - value.v));
                for point in [hue_point, sv_point] {
                    let marker = Circle::new(point, 4.5);
                    for (color, width) in [(BASE, 3.), (FG, 1.5)] {
                        painter.stroke(marker, &Stroke::new(width), color).draw();
                    }
                }
            })
            .alt_text(copy::WHEEL_ALT)
        })
    }

    fn update(self, a: &mut App, action: PointerAreaAction) {
        use crate::app::ColorDrag;
        use PointerAreaAction::*;
        if locked(a) || matches!(action, Cancelled) {
            a.color.drag = None;
            return;
        }
        let (Pressed { point, .. } | Moved { point, .. } | Released { point, .. }) = action else {
            return;
        };
        let delta = point - self.center;
        if matches!(action, Pressed { .. }) {
            a.color.drag = if (delta.hypot() - self.radius).abs() <= Self::HIT_RADIUS {
                Some(ColorDrag::Hue)
            } else if self.square.inflate(3., 3.).contains(point) {
                Some(ColorDrag::Tone)
            } else {
                None
            };
        }
        let mut color = Hsv::from_ink(
            a.active_editor().session.brush.ink,
            a.color.last_hue,
            a.color.last_saturation,
        );
        match a.color.drag {
            Some(ColorDrag::Hue) if delta.hypot() > 0.1 => {
                color.h = (delta.atan2() / TAU).rem_euclid(1.)
            }
            Some(ColorDrag::Tone) => {
                color.s = ((point.x - self.square.x0) / self.square.width()).clamp(0., 1.);
                color.v = 1. - ((point.y - self.square.y0) / self.square.height()).clamp(0., 1.);
            }
            _ => {}
        }
        a.color.last_hue = color.h;
        a.color.last_saturation = color.s;
        a.drawing_editor().session.brush.ink = color.ink();
        if matches!(action, Released { .. }) {
            a.color.drag = None
        }
    }
}

fn locked(app: &App) -> bool {
    app.active_editor().busy() || !matches!(app.overlay, Overlay::None) || app.document_pending()
}

pub(super) fn picker(
    app: &App,
    is_locked: bool,
    width: f64,
    height: f64,
) -> impl WidgetView<App> + use<> {
    let session = &app.active_editor().session;
    let ink = session.brush.ink;
    let [r, g, b, _] = ink;
    let value = Hsv::from_ink(ink, app.color.last_hue, app.color.last_saturation);
    let wheel = Wheel::new(width, height);
    let bound_colors = session
        .document
        .effective_color_set(session.active())
        .map(|(set, _)| set.colors.as_slice())
        .filter(|colors| !colors.is_empty());
    let strip_colors: Vec<[u8; 3]> = if let Some(colors) = bound_colors {
        colors.iter().copied().take(MAX_DOCK_SWATCHES).collect()
    } else {
        app.color.palette.to_vec()
    };
    let count = strip_colors.len().max(1) as f64;
    let swatch_gap = if count > 1. {
        ((width - count * SWATCH) / (count - 1.)).clamp(SWATCH_GAP_MIN, SWATCH_GAP_MAX)
    } else {
        0.
    };
    let input = PointerAreaView::new(move |a: &mut App, action| wheel.update(a, action));
    let swatches = strip_colors
        .into_iter()
        .map(|[r, g, b]| {
            let selected = ink[..3] == [r, g, b];
            button(label(" "), move |a: &mut App| {
                if !locked(a) {
                    let s = &mut a.drawing_editor().session;
                    let alpha = s.brush.ink[3];
                    s.brush.ink = [r, g, b, alpha];
                }
            })
            .disabled(is_locked)
            .background_color(Color::from_rgb8(r, g, b))
            .dims(SWATCH.px())
            .padding(0.px())
            .border(if selected { accent() } else { RAISED }, 1.px())
            .corner_radius((SWATCH / 2.).px())
        })
        .collect::<Vec<_>>();
    let editing_hex = app.color.hex_edit == Some(HexEditTarget::DockPrimary);
    let hex_header = if editing_hex {
        let preview_rgb = parse_hex_rgb(&app.color.hex_text).unwrap_or([r, g, b]);
        flex_row((
            sized_box(label(" "))
                .dims(17.px())
                .background_color(Color::from_rgb8(
                    preview_rgb[0],
                    preview_rgb[1],
                    preview_rgb[2],
                ))
                .border(
                    if app.color.hex_error {
                        ERROR_RED
                    } else {
                        hairline()
                    },
                    1.px(),
                )
                .corner_radius(5.px()),
            text_input(app.color.hex_text.clone(), |a: &mut App, text| {
                a.color.hex_text = text;
                a.color.hex_error = false;
            })
            .on_enter(|a: &mut App, text| {
                a.color.hex_text = text;
                commit_hex_edit(a);
            })
            .on_cancel(|a: &mut App, _| cancel_hex_edit(a))
            .placeholder(copy::HEX_PLACEHOLDER)
            .text_size(11.5)
            .flex(1.),
            button(label("✓").text_size(11.5).color(BASE), |a: &mut App| {
                commit_hex_edit(a);
            })
            .dims(22.px())
            .padding(0.px())
            .background_color(accent())
            .border_width(0.px())
            .corner_radius(5.px()),
        ))
        .gap(4.px())
        .height(PICKER_HEADER.px())
        .boxed()
    } else {
        flex_row((
            sized_box(label(" "))
                .dims(17.px())
                .background_color(Color::from_rgb8(r, g, b))
                .corner_radius(5.px()),
            hinted(
                button(
                    label(format_hex_rgb([r, g, b]))
                        .text_size(12.)
                        .color(FG)
                        .line_break_mode(LineBreaking::Clip),
                    |a: &mut App| {
                        if !locked(a) {
                            tap_hex_edit(a, HexEditTarget::DockPrimary);
                        }
                    },
                )
                .height(22.px())
                .padding(Padding::from_vh(2.px(), 4.px()))
                .background_color(Color::TRANSPARENT)
                .border_width(0.px())
                .corner_radius(5.px()),
                copy::HEX_TITLE,
                copy::HEX_DETAIL,
            ),
            (width >= SHOW_EDIT_HEX_MIN_WIDTH).then(|| {
                hinted(
                    button(
                        sized_box(icons::tinted(Icon::Edit, copy::EDIT_HEX_TITLE, MUTED))
                            .dims(12.px()),
                        |a: &mut App| {
                            if !locked(a) {
                                begin_hex_edit(a, HexEditTarget::DockPrimary);
                            }
                        },
                    )
                    .dims(20.px())
                    .padding(4.px())
                    .background_color(Color::TRANSPARENT)
                    .border_width(0.px())
                    .corner_radius(5.px()),
                    copy::EDIT_HEX_TITLE,
                    copy::EDIT_HEX_DETAIL,
                )
            }),
            FlexSpacer::Flex(1.),
            hinted(
                button(
                    sized_box(icons::symbol(
                        Icon::Palette,
                        copy::COLOR_SHEET,
                        app.color.sheet_open,
                    ))
                    .dims(14.px()),
                    |a: &mut App| a.dispatch(Palette),
                )
                .dims(24.px())
                .padding(5.px())
                .background_color(if app.color.sheet_open {
                    selected_bg()
                } else {
                    Color::TRANSPARENT
                })
                .border_width(0.px())
                .corner_radius(6.px()),
                copy::COLOR_SHEET,
                copy::COLOR_SHEET_DETAIL,
            ),
            button(
                flex_row((
                    sized_box(icons::symbol(Icon::Settings, mixer::TITLE, false)).dims(14.px()),
                    label("Mixer").text_size(12.).color(FG),
                ))
                .gap(5.px()),
                |a: &mut App| a.dispatch(Colors),
            )
            .height(24.px())
            .padding(Padding::from_vh(3.px(), 6.px()))
            .border_width(0.px())
            .corner_radius(6.px()),
        ))
        .gap(4.px())
        .height(PICKER_HEADER.px())
        .boxed()
    };
    flex_col((
        hex_header,
        sized_box(zstack((wheel.draw(value), input))).dims((width.px(), height.px())),
        flex_row(swatches).gap(swatch_gap.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(PICKER_GAP.px())
}

#[test]
fn swatches_round_trip_and_black_retains_hue() {
    for [r, g, b] in PALETTE {
        let ink = [r, g, b, 255];
        assert_eq!(Hsv::from_ink(ink, 0., 0.).ink(), ink);
    }
    let mut c = Hsv::from_ink([0, 0, 0, 255], 1. / 3., 1.);
    c.v = 1.;
    assert_eq!(c.ink(), [0, 255, 0, 255]);
}

#[test]
fn parse_hex_rgb_accepts_short_full_and_hashless_inputs() {
    assert_eq!(parse_hex_rgb("#18283C"), Some([0x18, 0x28, 0x3C]));
    assert_eq!(parse_hex_rgb("18283c"), Some([0x18, 0x28, 0x3C]));
    assert_eq!(parse_hex_rgb(" #f64 "), Some([0xFF, 0x66, 0x44]));
    assert_eq!(parse_hex_rgb("0aF"), Some([0x00, 0xAA, 0xFF]));
    assert_eq!(parse_hex_rgb("#12345"), None);
    assert_eq!(parse_hex_rgb("#GGGGGG"), None);
    assert_eq!(parse_hex_rgb("#éé"), None);
    assert_eq!(parse_hex_rgb("日本語"), None);
    assert_eq!(parse_hex_rgb("🔥"), None);
}
