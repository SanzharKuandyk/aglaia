//! Coverage and spacing are independent of the document and undo system.
use std::f64::consts::FRAC_1_SQRT_2;

use xilem::kurbo::{Point, Rect};

use crate::config::TOOL_DIAMETER;

use super::{Brush, Quality, Sample, Tip};

/// Paper stays fixed under the tip. A fine tooth sits over a coarser fiber pattern.
pub(super) fn paper(x: i32, y: i32) -> f64 {
    fn noise(x: i32, y: i32) -> f64 {
        let seed = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663);
        let value = (seed ^ (seed >> 11)).wrapping_mul(2654435761);
        f64::from(value >> 24) / 255.
    }
    0.64 * noise(x, y) + 0.26 * noise(x >> 1, y >> 1) + 0.10 * noise((x + y) >> 2, y >> 1)
}

struct Stamp {
    brush: Brush,
    radius: f64,
    pressure: f64,
}

/// A streamed stamp can rely on the previous solid core. Inside a packet,
/// adjacent stamps share the work according to the nearest center instead.
#[derive(Clone, Copy)]
pub(crate) enum Neighbors {
    Stream,
    Packet { next: Option<Sample> },
}

/// At constant pressure a circular dab only increases coverage where its
/// center is closer than the previous one. Intersect each scanline with
/// their perpendicular bisector. Keep the boundary pixel on either side
/// to avoid depending on rounding at large document coordinates.
struct Bisector {
    midpoint: Point,
    dx: f64,
    dy: f64,
}

impl Bisector {
    fn between(previous: Point, current: Point) -> Self {
        let direction = current - previous;
        Self {
            midpoint: previous.midpoint(current),
            dx: direction.x,
            dy: direction.y,
        }
    }

    fn clip(&self, y: f64, left: &mut i32, right: &mut i32) {
        let vertical = (y - self.midpoint.y) * self.dy;
        if self.dx == 0. {
            if vertical < 0. {
                *right = *left;
            }
            return;
        }
        let cross = self.midpoint.x - vertical / self.dx;
        if self.dx > 0. {
            *left = (*left).max(cross.floor() as i32);
        } else {
            *right = (*right).min(cross.ceil() as i32);
        }
    }
}

impl Stamp {
    fn coverage(&self, dx: f64, dy: f64, x: i32, y: i32) -> u8 {
        let r = self.radius;
        let b = self.brush;
        let d2 = dx * dx + dy * dy;
        if d2 > (r + 0.5) * (r + 0.5) {
            return 0;
        }
        let d = d2.sqrt();
        let softness = 1. - b.hardness as f64 / 100.;
        let mut k = match b.tip {
            Tip::Air => {
                let falloff = (1. - d2 / (r * r)).max(0.);
                falloff * (1. - softness + softness * falloff)
            }
            Tip::Flat => {
                let major = (dx + dy).abs() * FRAC_1_SQRT_2;
                let minor = (dy - dx).abs() * FRAC_1_SQRT_2;
                ((r * 0.86 - major).min(r * 0.31 - minor) + 0.5) / (1. + r * 0.33 * softness)
            }
            _ => (r + 0.5 - d) / (1. + r * softness),
        }
        .clamp(0., 1.);
        if b.grain > 0 && k > 0. {
            let tooth = paper(x, y);
            let texture = if b.tip == Tip::Pencil {
                let fibers = paper((2 * x + y).div_euclid(7), y - x.div_euclid(3));
                let tooth = 0.74 * tooth + 0.26 * fibers;
                let contact = (0.64 + 0.91 * self.pressure - tooth * 1.78).clamp(0., 1.);
                contact * (0.29 + 0.71 * self.pressure)
            } else if b.tip == Tip::Pastel {
                // Scattered pigment on rough paper. Keep all noise in page coordinates.
                let clusters = paper(x.div_euclid(4), y.div_euclid(3));
                let drag = paper((x + y).div_euclid(8), (x - y).div_euclid(2));
                let relief = 0.43 * tooth + 0.34 * clusters + 0.23 * drag;
                let contact = (0.55 + self.pressure * 0.95 - relief * 1.97).clamp(0., 1.);
                contact * contact * (3. - 2. * contact)
            } else {
                1. - tooth
            };
            k *= 1. - (1. - texture) * b.grain as f64 / 100.;
        }
        if matches!(b.tip, Tip::Air | Tip::Wash) {
            k *= 0.3 + 0.7 * self.pressure
        }
        let raw = k * b.opacity as f64 * 2.55;
        // Break up 8-bit banding on soft brush falloffs without altering solid cores.
        if (b.hardness < 80 || matches!(b.tip, Tip::Air | Tip::Wash)) && raw > 0. && raw < 254.5 {
            const BAYER: [f64; 16] = [
                0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.,
            ];
            let dither = BAYER[((y & 3) * 4 + (x & 3)) as usize] / 16. - 0.5;
            (raw + dither * 0.75).round().clamp(0., 255.) as u8
        } else {
            raw.round() as u8
        }
    }

    fn rows(
        &self,
        point: Point,
        previous: Option<Point>,
        neighbors: Neighbors,
        bounds: Rect,
        emit: &mut impl FnMut(i32, i32, &[u8]),
    ) {
        let outer = self.radius + 0.5;
        let left = ((point.x - outer).floor() as i32).max(bounds.x0 as i32);
        let right = ((point.x + outer).ceil() as i32).min(bounds.x1 as i32);
        if left >= right {
            return;
        }
        let top = ((point.y - outer).floor() as i32).max(bounds.y0 as i32);
        let bottom = ((point.y + outer).ceil() as i32).min(bounds.y1 as i32);
        // One extra pixel per side for edge filtering and outward rounding.
        let mut row = [0; *TOOL_DIAMETER.end() as usize + 2];
        // The accumulator uses peak coverage. With unchanged pressure, the
        // solid core of the last circular stamp can never get darker, even
        // with grain (it is anchored to document coordinates).
        let core = self.radius * f64::from(self.brush.hardness) / 100. - 0.5;
        let radial = previous.filter(|_| self.brush.tip != Tip::Flat);
        let bisector = radial.map(|p| Bisector::between(p, point));
        let (previous, following) = match neighbors {
            Neighbors::Stream => (
                radial.filter(|_| core >= 4. && self.brush.tip != Tip::Air),
                None,
            ),
            Neighbors::Packet { next } => {
                // The previous dab may have delegated part of its core to us.
                let split = next
                    .filter(|s| s.pressure == self.pressure && self.brush.tip != Tip::Flat)
                    .map(|s| Bisector::between(s.position, point));
                (None, split)
            }
        };
        for y in top..bottom {
            let dy = y as f64 + 0.5 - point.y;
            let reach = (outer * outer - dy * dy).max(0.).sqrt();
            let mut left = left.max((point.x - reach).floor() as i32);
            let mut right = right.min((point.x + reach).ceil() as i32);
            if let Some(split) = &bisector {
                split.clip(f64::from(y) + 0.5, &mut left, &mut right);
            }
            if let Some(split) = &following {
                split.clip(f64::from(y) + 0.5, &mut left, &mut right);
            }
            if left >= right {
                continue;
            }
            let mut draw = |start: i32, end: i32| {
                if start >= end {
                    return;
                }
                let values = &mut row[..(end - start) as usize];
                for (j, value) in values.iter_mut().enumerate() {
                    let x = start + j as i32;
                    *value = self.coverage(x as f64 + 0.5 - point.x, dy, x, y);
                }
                emit(y, start, values);
            };
            if let Some(p) = previous {
                let height = y as f64 + 0.5 - p.y;
                let chord = core * core - height * height;
                if chord > 0. {
                    let reach = chord.sqrt();
                    let lo = (p.x - 0.5 - reach).ceil() as i32;
                    let hi = (p.x - 0.5 + reach).floor() as i32 + 1;
                    draw(left, lo.min(right));
                    draw(hi.max(left), right);
                    continue;
                }
            }
            draw(left, right);
        }
    }
}

impl Brush {
    fn radius(self, pressure: f64) -> f64 {
        let pressure = pressure.clamp(0., 1.);
        let curve = if self.tip == Tip::Nib {
            pressure * pressure.sqrt()
        } else {
            pressure
        };
        (self.diameter.min(*TOOL_DIAMETER.end()) as f64
            * 0.5
            * (1. - self.sensitivity as f64 / 100. * (1. - curve)))
            .max(0.4)
    }

    pub(crate) fn spans(
        self,
        from: Option<Sample>,
        to: Sample,
        neighbors: Neighbors,
        bounds: Rect,
        mut emit: impl FnMut(i32, i32, &[u8]),
    ) {
        let mut previous = from
            .filter(|p| p.pressure == to.pressure)
            .map(|p| p.position);
        let from = from.unwrap_or(to);
        let delta = to.position - from.position;
        let distance = delta.hypot();
        let spacing = match self.quality {
            Quality::Fast => 0.62,
            Quality::Balanced => 0.32,
            Quality::Fine => 0.14,
        };
        let interval = (self.radius(from.pressure.min(to.pressure)) * spacing).max(0.5);
        // The previous segment already deposited its final stamp. A tap
        // and a stationary change in pressure still need one stamp each.
        let steps = ((distance / interval).ceil() as usize).max(1);
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let pressure = (from.pressure + (to.pressure - from.pressure) * t).clamp(0., 1.);
            let stamp = Stamp {
                brush: self,
                radius: self.radius(pressure),
                pressure,
            };
            let point = from.position.lerp(to.position, t);
            stamp.rows(point, previous, neighbors, bounds, &mut emit);
            if previous.is_some() {
                previous = Some(point);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipping_covered_interiors_preserves_the_full_stamp_mask() {
        let bounds = Rect::new(-64., -64., 64., 64.);
        for tip in [
            Tip::Round,
            Tip::Nib,
            Tip::Pencil,
            Tip::Wash,
            Tip::Pastel,
            Tip::Flat,
            Tip::Air,
        ] {
            let brush = Brush {
                tip,
                diameter: 64,
                hardness: 88,
                opacity: 70,
                grain: 60,
                ..Brush::default()
            };
            let mut reference = vec![0u8; 128 * 128];
            let mut actual = reference.clone();
            let mut previous = None;
            for (x, y, p) in [
                (-40., -51., 1.),
                (-37.5, -48., 1.),
                (-23., -37., 1.),
                (-23., -37., 0.4),
                (-10., -33., 0.4),
                (13., -29., 0.4),
                (46., 48., 1.),
                (53., 54., 1.),
                (53., 52.7, 1.),
                (53., 56., 1.),
                (48., 56., 1.),
                (47.97, 55.99, 1.),
                (16., 29., 1.),
            ] {
                let point = Point::new(x, y);
                let stamp = Stamp {
                    brush,
                    pressure: p,
                    radius: brush.radius(p),
                };
                let current = Sample {
                    position: point,
                    pressure: p,
                };
                let add = |mask: &mut [u8], y: i32, x: i32, values: &[u8]| {
                    let start = ((y + 64) * 128 + x + 64) as usize;
                    for (dst, &src) in mask[start..].iter_mut().zip(values) {
                        *dst = (*dst).max(src);
                    }
                };
                let last = previous
                    .filter(|s: &Sample| s.pressure == p)
                    .map(|s| s.position);
                stamp.rows(point, last, Neighbors::Stream, bounds, &mut |y, x, v| {
                    add(&mut actual, y, x, v)
                });
                for y in -64..64 {
                    for x in -64..64 {
                        let a = stamp.coverage(
                            x as f64 + 0.5 - point.x,
                            y as f64 + 0.5 - point.y,
                            x,
                            y,
                        );
                        add(&mut reference, y, x, &[a]);
                    }
                }
                assert!(actual == reference, "{tip:?} at {point:?}");
                previous = Some(current);
            }
        }
    }
}
