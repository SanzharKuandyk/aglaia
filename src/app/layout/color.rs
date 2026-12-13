//! The picker's working hue survives black and gray, where RGB has no hue.
use super::*;
use crate::app::widgets::{PointerAreaAction, PointerAreaView};
use xilem::{
    kurbo::{Circle, Point, Rect, Stroke, Vec2},
    masonry::imaging::Painter,
    peniko::Gradient,
    view::canvas,
};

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
    fn new(height: f64) -> Self {
        let center = Point::new(89., height / 2.);
        let radius = height / 2. - 8.;
        let side = ((radius - 10.) * 1.36).floor();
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
                let rainbow =
                    Gradient::new_sweep(center, 0., std::f32::consts::TAU).with_stops(stops);
                painter
                    .stroke(Circle::new(center, radius), &Stroke::new(15.), &rainbow)
                    .draw();
                let rect = square.to_rounded_rect(4.);
                let saturation = Gradient::new_linear(square.origin(), (square.x1, square.y0))
                    .with_stops([(0., Color::WHITE), (1., hue(value.h))]);
                let shadow = Gradient::new_linear(square.origin(), (square.x0, square.y1))
                    .with_stops([(0., Color::TRANSPARENT), (1., Color::BLACK)]);
                painter.fill(rect, &saturation).draw();
                painter.fill(rect, &shadow).draw();
                let hue_point = center + Vec2::from_angle(value.h * std::f64::consts::TAU) * radius;
                let sv_point =
                    square.origin() + (square.width() * value.s, square.height() * (1. - value.v));
                for point in [hue_point, sv_point] {
                    let marker = Circle::new(point, 4.5);
                    for (color, width) in [(BASE, 3.), (FG, 1.5)] {
                        painter.stroke(marker, &Stroke::new(width), color).draw();
                    }
                }
            })
            .alt_text("Hue ring and saturation / value square")
        })
    }

    fn update(self, a: &mut App, action: PointerAreaAction) {
        use crate::app::ColorDrag;
        use PointerAreaAction::*;
        if locked(a) || matches!(action, Cancelled) {
            a.color_drag = None;
            return;
        }
        let (Pressed { point, .. } | Moved { point, .. } | Released { point, .. }) = action else {
            return;
        };
        let delta = point - self.center;
        if matches!(action, Pressed { .. }) {
            a.color_drag = if (delta.hypot() - self.radius).abs() <= 10. {
                Some(ColorDrag::Hue)
            } else if self.square.inflate(3., 3.).contains(point) {
                Some(ColorDrag::Tone)
            } else {
                None
            };
        }
        let mut color = Hsv::from_ink(a.editor.session.brush.ink, a.last_hue, a.last_saturation);
        match a.color_drag {
            Some(ColorDrag::Hue) if delta.hypot() > 0.1 => {
                color.h = (delta.atan2() / std::f64::consts::TAU).rem_euclid(1.)
            }
            Some(ColorDrag::Tone) => {
                color.s = ((point.x - self.square.x0) / self.square.width()).clamp(0., 1.);
                color.v = 1. - ((point.y - self.square.y0) / self.square.height()).clamp(0., 1.);
            }
            _ => {}
        }
        a.last_hue = color.h;
        a.last_saturation = color.s;
        a.editor.session.brush.ink = color.ink();
        if matches!(action, Released { .. }) {
            a.color_drag = None
        }
    }
}
fn locked(app: &App) -> bool {
    app.editor.busy()
        || !matches!(app.overlay, Overlay::None)
        || matches!(app.pending, Some(Open | Fill))
}

pub(super) fn picker(app: &App, locked: bool) -> impl WidgetView<App> + use<> {
    let ink = app.editor.session.brush.ink;
    let [r, g, b, _] = ink;
    let value = Hsv::from_ink(ink, app.last_hue, app.last_saturation);
    let height = if app.short { 110. } else { 162. };
    let wheel = Wheel::new(height);
    let input = PointerAreaView(
        move |a: &mut App, action| wheel.update(a, action),
        None,
        None,
    );
    let swatches = app
        .palette
        .into_iter()
        .map(|[r, g, b]| {
            let selected = ink == [r, g, b, 255];
            button(label(" "), move |a: &mut App| {
                a.editor.session.brush.ink = [r, g, b, 255]
            })
            .disabled(locked)
            .background_color(Color::from_rgb8(r, g, b))
            .dims(20.px())
            .padding(0.px())
            .border(if selected { FG } else { RAISED }, 1.px())
            .corner_radius(10.px())
        })
        .collect::<Vec<_>>();
    flex_col((
        flex_row((
            sized_box(label(" "))
                .dims(17.px())
                .background_color(Color::from_rgb8(r, g, b))
                .corner_radius(5.px()),
            label(format!("#{r:02X}{g:02X}{b:02X}"))
                .text_size(12.)
                .color(FG),
            FlexSpacer::Flex(1.),
            tab("Mixer", false, Colors),
        ))
        .gap(6.px()),
        sized_box(zstack((wheel.draw(value), input))).dims((178.px(), height.px())),
        flex_row(swatches).gap(6.px()),
    ))
    .cross_axis_alignment(CrossAxisAlignment::Stretch)
    .gap(6.px())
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
