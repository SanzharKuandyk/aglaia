//! Continuous, direction-following ink. A stroke joins corresponding fibers
//! instead of rotating a comb of overlapping stamps at every input sample.
use xilem::kurbo::{Point, Rect, Vec2};

use super::Quality;
use super::{Brush, Sample, Tip};

#[derive(Clone, Copy)]
struct Knot {
    sample: Sample,
    axis: Vec2,
    length: f64,
}

#[derive(Default)]
pub(crate) struct Ribbon {
    last: Option<Knot>,
    // A terminal pass only needs links near the pen-up point. Retain geometry
    // so crossing an earlier part of the stroke preserves the underlying ink.
    links: Vec<(Knot, Knot)>,
    leg_start: usize,
}

impl Tip {
    pub(crate) fn directional(self) -> bool {
        matches!(
            self,
            Self::Flick | Self::Lock | Self::Silk | Self::Rake | Self::Shine
        )
    }
}

// Lateral offset, relative width and strength. The asymmetry is intentional.
// Each entry describes a whole continuous line in the bundle.
type Fiber = (f64, f64, f64);

fn fibers(tip: Tip) -> &'static [Fiber] {
    match tip {
        Tip::Flick => &[(0., 1., 1.)],
        Tip::Lock => &[
            (-0.16, 0.67, 1.),
            (0.46, 0.24, 0.94),
            (0.86, 0.048, 0.88),
            (-0.93, 0.025, 0.77),
        ],
        Tip::Silk => &[
            (-0.87, 0.024, 0.62),
            (-0.55, 0.07, 0.94),
            (-0.39, 0.025, 0.67),
            (0.12, 0.12, 1.),
            (0.63, 0.05, 0.85),
        ],
        Tip::Rake => &[
            (-0.88, 0.04, 0.64),
            (-0.66, 0.088, 1.),
            (-0.43, 0.043, 0.92),
            (-0.18, 0.052, 0.77),
            (0.14, 0.092, 0.96),
            (0.3, 0.04, 0.76),
            (0.62, 0.095, 1.),
            (0.86, 0.034, 0.66),
        ],
        Tip::Shine => &[
            (-0.82, 0.072, 0.53),
            (-0.57, 0.124, 0.84),
            (-0.22, 0.17, 1.),
            (0.12, 0.12, 0.91),
            (0.36, 0.064, 0.66),
            (0.74, 0.14, 0.91),
        ],
        _ => unreachable!("only directional brushes use fibers"),
    }
}

impl Ribbon {
    pub fn is_tap(&self) -> bool {
        self.links.is_empty() && self.last.is_some()
    }

    pub fn disconnect(&mut self) {
        self.last = None;
        self.leg_start = self.links.len();
    }

    pub fn extend(
        &mut self,
        brush: Brush,
        to: Sample,
        bounds: Rect,
        emit: &mut impl FnMut(i32, i32, &[u8]),
    ) -> Result<(), &'static str> {
        let Some(mut start) = self.last else {
            self.last = Some(Knot {
                sample: to,
                axis: Vec2::ZERO,
                length: 0.,
            });
            return Ok(());
        };
        let step = to.position - start.sample.position;
        let distance = step.hypot();
        if distance < 0.001 {
            return Ok(());
        }
        if self.links.len() >= 65_536 {
            return Err("Stroke too long. Use shorter strokes.");
        }
        let mut axis = Vec2::new(-step.y, step.x) / distance;
        if start.axis == Vec2::ZERO {
            start.axis = axis
        }
        if start.axis.dot(axis) < 0. {
            axis = -axis;
        }
        let response = (distance / (brush.diameter as f64 * 0.28)).clamp(0.18, 1.);
        axis = (start.axis * (1. - response) + axis * response).normalize();
        let end = Knot {
            sample: to,
            axis,
            length: start.length + distance,
        };
        self.last = Some(end);
        self.links.push((start, end));
        draw_link(brush, start, end, bounds, f64::INFINITY, emit);
        Ok(())
    }

    pub fn tail(&self, brush: Brush, bounds: Rect) -> Option<Tail> {
        let end = self.last?;
        if end.length < 1. || !matches!(brush.tip, Tip::Flick | Tip::Lock | Tip::Silk | Tip::Shine)
        {
            return None;
        }
        let reach = fade_length(brush) + brush.diameter as f64 * 0.5 + 3.;
        let area = Rect::from_center_size(end.sample.position, (2. * reach, 2. * reach))
            .expand()
            .intersect(bounds);
        let width = area.width() as usize;
        let mut mask = vec![0; width * area.height() as usize];
        for (index, &(a, b)) in self.links.iter().enumerate() {
            let margin = brush.diameter as f64 * 0.5 + 2.;
            if Rect::from_points(a.sample.position, b.sample.position)
                .inflate(margin, margin)
                .intersect(area)
                .area()
                == 0.
            {
                continue;
            }
            let finish = if index >= self.leg_start {
                end.length
            } else {
                f64::INFINITY
            };
            draw_link(brush, a, b, area, finish, &mut |y, x, row| {
                let i = (y - area.y0 as i32) as usize * width + (x - area.x0 as i32) as usize;
                for (dst, &src) in mask[i..].iter_mut().zip(row) {
                    *dst = (*dst).max(src)
                }
            });
        }
        Some(Tail { area, mask })
    }
}

pub(crate) struct Tail {
    pub area: Rect,
    mask: Vec<u8>,
}

impl Tail {
    pub fn coverage(&self, x: i32, y: i32) -> u8 {
        self.mask[(y - self.area.y0 as i32) as usize * self.area.width() as usize
            + (x - self.area.x0 as i32) as usize]
    }
}

fn fade_length(brush: Brush) -> f64 {
    (brush.diameter as f64 * 2.2).clamp(14., 72.)
}

fn draw_link(
    brush: Brush,
    a: Knot,
    b: Knot,
    bounds: Rect,
    finish: f64,
    emit: &mut impl FnMut(i32, i32, &[u8]),
) {
    let span = b.length - a.length;
    let resolution = match brush.quality {
        Quality::Fast => 24.,
        Quality::Balanced => 12.,
        Quality::Fine => 6.,
    };
    let steps = (span / resolution).ceil() as usize;
    let envelope = |t: f64| {
        let pressure =
            (a.sample.pressure + (b.sample.pressure - a.sample.pressure) * t).clamp(0., 1.);
        let radius = (brush.diameter as f64 * 0.5)
            * (1. - brush.sensitivity as f64 / 100. * (1. - pressure));
        let center = a.sample.position.lerp(b.sample.position, t);
        let axis = a.axis + (b.axis - a.axis) * t;
        (center, axis, radius)
    };
    let mut start = envelope(0.);
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        let end = envelope(t);
        for &(offset, width, opacity) in fibers(brush.tip) {
            let point = |(center, axis, radius): (Point, Vec2, f64)| {
                (
                    center + axis * (radius * offset),
                    (radius * width).max(0.37),
                )
            };
            let segment = Segment {
                from: point(start),
                to: point(end),
                length: span / steps as f64,
                at: a.length + span * (step - 1) as f64 / steps as f64,
                opacity,
            };
            segment.draw(brush, bounds, finish, emit)
        }
        start = end;
    }
}

struct Segment {
    from: (Point, f64),
    to: (Point, f64),
    at: f64,
    length: f64,
    opacity: f64,
}

impl Segment {
    fn draw(
        &self,
        brush: Brush,
        bounds: Rect,
        finish: f64,
        emit: &mut impl FnMut(i32, i32, &[u8]),
    ) {
        let (a, r0) = self.from;
        let (b, r1) = self.to;
        let vector = b - a;
        let inv = vector.hypot2().max(1e-9).recip();
        let outer = r0.max(r1) + 0.5;
        let rect = Rect::from_points(a, b)
            .inflate(outer, outer)
            .expand()
            .intersect(bounds);
        if rect.area() == 0. {
            return;
        }
        let mut row = [0u8; 288];
        let softness = 1. - brush.hardness as f64 / 100.;
        let gain = self.opacity * brush.opacity as f64 * 2.55;
        let taper = fade_length(brush);
        for y in rect.y0 as i32..rect.y1 as i32 {
            let span = &mut row[..rect.width() as usize];
            for (i, value) in span.iter_mut().enumerate() {
                let x = rect.x0 as i32 + i as i32;
                let delta = Point::new(x as f64 + 0.5, y as f64 + 0.5) - a;
                let u = (delta.dot(vector) * inv).clamp(0., 1.);
                let at = self.at + self.length * u;
                let entrance = if brush.tip == Tip::Flick {
                    (at / (taper * 0.45)).clamp(0.04, 1.)
                } else {
                    1.
                };
                let end = ((finish - at) / taper).clamp(0.025, 1.);
                let radius = (r0 + (r1 - r0) * u) * entrance.min(end);
                let d = (delta - vector * u).hypot();
                let mut amount = ((radius + 0.5 - d) / (1. + softness * radius)).clamp(0., 1.);
                if amount > 0. && brush.grain != 0 {
                    amount *= 1. - super::stamp::paper(x, y) * brush.grain as f64 / 100.;
                }
                *value = (amount * gain).round() as u8;
            }
            emit(y, rect.x0 as i32, span)
        }
    }
}
