//! Continuous, direction-following ink. A stroke joins corresponding fibers
//! along smooth cubic Hermite curves instead of rotating overlapping stamps.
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
    // Retain geometry plus previous knot position for smooth Catmull-Rom tangents
    // and pen-up taper re-evaluation across crossings.
    links: Vec<(Option<Point>, Knot, Knot)>,
    leg_start: usize,
}

impl Tip {
    pub(crate) fn directional(self) -> bool {
        matches!(
            self,
            Self::Flick
                | Self::Lock
                | Self::Silk
                | Self::Rake
                | Self::Shine
                | Self::OutlineLock
                | Self::ShadeRibbon
        )
    }

    pub(crate) fn dual_color(self) -> bool {
        matches!(self, Self::OutlineLock | Self::ShadeRibbon)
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
        Tip::OutlineLock | Tip::ShadeRibbon => &[(0., 1., 1.)],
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
        let min_step = if self.links.len() > self.leg_start
            && (to.pressure - start.sample.pressure).abs() <= 0.08
        {
            (brush.diameter as f64 * 0.08).clamp(0.5, 16.)
        } else {
            0.001
        };
        if distance < min_step {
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
        let prev = if self.links.len() > self.leg_start {
            self.links.last().map(|(_, a, _)| a.sample.position)
        } else {
            None
        };
        let end = Knot {
            sample: to,
            axis,
            length: start.length + distance,
        };
        self.last = Some(end);
        self.links.push((prev, start, end));
        draw_link(brush, prev, start, end, bounds, f64::INFINITY, emit);
        Ok(())
    }

    pub fn extend_dual(
        &mut self,
        brush: Brush,
        to: Sample,
        bounds: Rect,
        emit: &mut impl FnMut(i32, i32, &[(u8, u8)]),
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
        let min_step = if self.links.len() > self.leg_start
            && (to.pressure - start.sample.pressure).abs() <= 0.08
        {
            (brush.diameter as f64 * 0.08).clamp(0.5, 16.)
        } else {
            0.001
        };
        if distance < min_step {
            return Ok(());
        }
        if self.links.len() >= 65_536 {
            return Err("Stroke too long. Use shorter strokes.");
        }
        let mut axis = Vec2::new(-step.y, step.x) / distance;
        if start.axis == Vec2::ZERO {
            start.axis = axis;
        }
        if start.axis.dot(axis) < 0. {
            axis = -axis;
        }
        let response = (distance / (brush.diameter as f64 * 0.28)).clamp(0.18, 1.);
        axis = (start.axis * (1. - response) + axis * response).normalize();
        let prev = if self.links.len() > self.leg_start {
            self.links.last().map(|(_, a, _)| a.sample.position)
        } else {
            None
        };
        let end = Knot {
            sample: to,
            axis,
            length: start.length + distance,
        };
        self.last = Some(end);
        self.links.push((prev, start, end));
        draw_link_dual(brush, prev, start, end, bounds, f64::INFINITY, emit);
        Ok(())
    }

    pub fn tail(&self, brush: Brush, bounds: Rect) -> Option<Tail> {
        let end = self.last?;
        if end.length < 1.
            || !matches!(
                brush.tip,
                Tip::Flick
                    | Tip::Lock
                    | Tip::Silk
                    | Tip::Shine
                    | Tip::OutlineLock
                    | Tip::ShadeRibbon
            )
        {
            return None;
        }
        let reach = fade_length(brush) + brush.diameter as f64 * 0.5 + 3.;
        let area = Rect::from_center_size(end.sample.position, (2. * reach, 2. * reach))
            .expand()
            .intersect(bounds);
        let width = area.width() as usize;
        let mut mask = vec![0; width * area.height() as usize];
        let mut mix = brush
            .tip
            .dual_color()
            .then(|| vec![0u8; width * area.height() as usize]);
        for (index, &(prev, a, b)) in self.links.iter().enumerate() {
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
            if let Some(mix_buf) = mix.as_mut() {
                draw_link_dual(brush, prev, a, b, area, finish, &mut |y, x, row| {
                    let i = (y - area.y0 as i32) as usize * width + (x - area.x0 as i32) as usize;
                    for ((dst, dst_mix), &(src_a, src_m)) in
                        mask[i..].iter_mut().zip(mix_buf[i..].iter_mut()).zip(row)
                    {
                        if brush.tip == Tip::OutlineLock {
                            *dst = (*dst).max(src_a);
                            *dst_mix = (*dst_mix).max(src_m);
                        } else if src_a > *dst {
                            *dst = src_a;
                            *dst_mix = src_m;
                        }
                    }
                });
            } else {
                draw_link(brush, prev, a, b, area, finish, &mut |y, x, row| {
                    let i = (y - area.y0 as i32) as usize * width + (x - area.x0 as i32) as usize;
                    for (dst, &src) in mask[i..].iter_mut().zip(row) {
                        *dst = (*dst).max(src)
                    }
                });
            }
        }
        Some(Tail { area, mask, mix })
    }
}

pub(crate) struct Tail {
    pub area: Rect,
    mask: Vec<u8>,
    mix: Option<Vec<u8>>,
}

impl Tail {
    pub fn coverage(&self, x: i32, y: i32) -> u8 {
        self.mask[(y - self.area.y0 as i32) as usize * self.area.width() as usize
            + (x - self.area.x0 as i32) as usize]
    }

    pub fn color_mix(&self, x: i32, y: i32) -> Option<u8> {
        let idx = (y - self.area.y0 as i32) as usize * self.area.width() as usize
            + (x - self.area.x0 as i32) as usize;
        self.mix.as_ref().map(|buf| buf[idx])
    }
}

fn fade_length(brush: Brush) -> f64 {
    (brush.diameter as f64 * 2.2).clamp(14., 72.)
}

fn hermite(p0: Point, m0: Vec2, p1: Point, m1: Vec2, t: f64) -> Point {
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2. * t3 - 3. * t2 + 1.;
    let h10 = t3 - 2. * t2 + t;
    let h01 = -2. * t3 + 3. * t2;
    let h11 = t3 - t2;
    Point::new(
        h00 * p0.x + h10 * m0.x + h01 * p1.x + h11 * m1.x,
        h00 * p0.y + h10 * m0.y + h01 * p1.y + h11 * m1.y,
    )
}

fn draw_link(
    brush: Brush,
    prev: Option<Point>,
    a: Knot,
    b: Knot,
    bounds: Rect,
    finish: f64,
    emit: &mut impl FnMut(i32, i32, &[u8]),
) {
    let span = b.length - a.length;
    let resolution: f64 = match brush.quality {
        Quality::Fast => 20.,
        Quality::Balanced => 10.,
        Quality::Fine => 5.,
    };
    let resolution = resolution.max(brush.diameter as f64 * 0.25);
    let chord = b.sample.position - a.sample.position;
    let chord_len = chord.hypot();
    let m0 = prev.map_or(chord, |p| {
        // Follow incoming direction on smooth bends; pivot cleanly on sharp reversals.
        let incoming = a.sample.position - p;
        let in_len = incoming.hypot();
        if in_len <= 1e-6 || chord_len <= 1e-6 {
            return chord;
        }
        let cos = (incoming.dot(chord) / (in_len * chord_len)).clamp(-1., 1.);
        if cos <= 0. {
            return chord;
        }
        let blended = incoming / in_len + chord / chord_len;
        if blended.hypot2() <= 1e-9 {
            return chord;
        }
        let tangent = blended.normalize() * chord_len;
        chord + (tangent - chord) * (cos * 0.75)
    });
    let bend = (m0 - chord).hypot();
    let min_steps = if bend > 0.75 { 3 } else { 1 };
    let steps = ((span / resolution).ceil() as usize).max(min_steps);
    let envelope = |t: f64| {
        let pressure =
            (a.sample.pressure + (b.sample.pressure - a.sample.pressure) * t).clamp(0., 1.);
        let velocity = (a.sample.velocity + (b.sample.velocity - a.sample.velocity) * t).max(0.);
        let radius = brush.radius(pressure, velocity);
        let center = if prev.is_some() && bend > 0.2 {
            hermite(a.sample.position, m0, b.sample.position, chord, t)
        } else {
            a.sample.position.lerp(b.sample.position, t)
        };
        let axis = a.axis + (b.axis - a.axis) * t;
        (center, axis, radius, pressure)
    };
    let mut start = envelope(0.);
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        let end = envelope(t);
        for &(offset, width, opacity) in fibers(brush.tip) {
            let point = |(center, axis, radius, _): (Point, Vec2, f64, f64)| {
                (
                    center + axis * (radius * offset),
                    (radius * width).max(0.37),
                )
            };
            let segment = Segment {
                from: point(start),
                to: point(end),
                pressure: (start.3, end.3),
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
    pressure: (f64, f64),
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
        // Wide directional brushes up to TOOL_DIAMETER plus half-pixel rounding.
        let mut row = [0u8; *crate::config::TOOL_DIAMETER.end() as usize + 64];
        if rect.width() as usize > row.len() {
            return;
        }
        let softness = 1. - brush.hardness as f64 / 100.;
        let gain = self.opacity * brush.opacity as f64 * 2.55;
        let taper = fade_length(brush);
        let grain_scale = f64::from(brush.grain) / 100.;
        let op0 = brush.opacity_factor(self.pressure.0).clamp(0.05, 1.);
        let op1 = brush.opacity_factor(self.pressure.1).clamp(0.05, 1.);
        for y in rect.y0 as i32..rect.y1 as i32 {
            let span = &mut row[..rect.width() as usize];
            for (i, value) in span.iter_mut().enumerate() {
                let x = rect.x0 as i32 + i as i32;
                let delta = Point::new(x as f64 + 0.5, y as f64 + 0.5) - a;
                let u = (delta.dot(vector) * inv).clamp(0., 1.);
                let at = self.at + self.length * u;
                let entrance = match brush.tip {
                    Tip::Flick => (at / (taper * 0.45)).clamp(0.04, 1.),
                    Tip::Lock | Tip::Silk | Tip::Shine => (at / (taper * 0.55)).clamp(0.08, 1.),
                    _ => 1.,
                };
                let end = ((finish - at) / taper).clamp(0.025, 1.);
                let radius = (r0 + (r1 - r0) * u) * entrance.min(end);
                let lim = radius + 0.5;
                let d2 = (delta - vector * u).hypot2();
                if d2 >= lim * lim {
                    *value = 0;
                    continue;
                }
                let mut amount = ((lim - d2.sqrt()) / (1. + softness * radius)).clamp(0., 1.);
                if brush.opacity_pressure > 0 {
                    amount *= op0 + (op1 - op0) * u;
                }
                if brush.grain != 0 {
                    amount *= 1. - (1. - super::stamp::paper_height(x, y)) * grain_scale;
                }
                *value = (amount * gain).round() as u8;
            }
            emit(y, rect.x0 as i32, span)
        }
    }
}

fn draw_link_dual(
    brush: Brush,
    prev: Option<Point>,
    a: Knot,
    b: Knot,
    bounds: Rect,
    finish: f64,
    emit: &mut impl FnMut(i32, i32, &[(u8, u8)]),
) {
    let span = b.length - a.length;
    let resolution: f64 = match brush.quality {
        Quality::Fast => 20.,
        Quality::Balanced => 10.,
        Quality::Fine => 5.,
    };
    let resolution = resolution.max(brush.diameter as f64 * 0.25);
    let chord = b.sample.position - a.sample.position;
    let chord_len = chord.hypot();
    let m0 = prev.map_or(chord, |p| {
        let incoming = a.sample.position - p;
        let in_len = incoming.hypot();
        if in_len <= 1e-6 || chord_len <= 1e-6 {
            return chord;
        }
        let cos = (incoming.dot(chord) / (in_len * chord_len)).clamp(-1., 1.);
        if cos <= 0. {
            return chord;
        }
        let blended = incoming / in_len + chord / chord_len;
        if blended.hypot2() <= 1e-9 {
            return chord;
        }
        let tangent = blended.normalize() * chord_len;
        chord + (tangent - chord) * (cos * 0.75)
    });
    let bend = (m0 - chord).hypot();
    let min_steps = if bend > 0.75 { 3 } else { 1 };
    let steps = ((span / resolution).ceil() as usize).max(min_steps);
    let envelope = |t: f64| {
        let pressure =
            (a.sample.pressure + (b.sample.pressure - a.sample.pressure) * t).clamp(0., 1.);
        let velocity = (a.sample.velocity + (b.sample.velocity - a.sample.velocity) * t).max(0.);
        let radius = brush.radius(pressure, velocity).max(0.5);
        let center = if prev.is_some() && bend > 0.2 {
            hermite(a.sample.position, m0, b.sample.position, chord, t)
        } else {
            a.sample.position.lerp(b.sample.position, t)
        };
        let axis = (a.axis + (b.axis - a.axis) * t).normalize();
        (center, axis, radius, pressure)
    };
    let mut start = envelope(0.);
    let mut row = [(0u8, 0u8); *crate::config::TOOL_DIAMETER.end() as usize + 64];
    let softness = 1. - brush.hardness as f64 / 100.;
    let gain = brush.opacity as f64 * 2.55;
    let taper = fade_length(brush);
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        let end = envelope(t);
        let (p0, ax0, r0, pr0) = start;
        let (p1, ax1, r1, pr1) = end;
        let vector = p1 - p0;
        let inv = vector.hypot2().max(1e-9).recip();
        let outer = r0.max(r1) + 0.5;
        let rect = Rect::from_points(p0, p1)
            .inflate(outer, outer)
            .expand()
            .intersect(bounds);
        if rect.area() > 0. && (rect.width() as usize) <= row.len() {
            let seg_at = a.length + span * (step - 1) as f64 / steps as f64;
            let seg_len = span / steps as f64;
            let grain_scale = f64::from(brush.grain) / 100.;
            let op0 = brush.opacity_factor(pr0).clamp(0.05, 1.);
            let op1 = brush.opacity_factor(pr1).clamp(0.05, 1.);
            for y in rect.y0 as i32..rect.y1 as i32 {
                let span_out = &mut row[..rect.width() as usize];
                for (i, slot) in span_out.iter_mut().enumerate() {
                    let x = rect.x0 as i32 + i as i32;
                    let delta = Point::new(x as f64 + 0.5, y as f64 + 0.5) - p0;
                    let u = (delta.dot(vector) * inv).clamp(0., 1.);
                    let at = seg_at + seg_len * u;
                    let entrance = (at / (taper * 0.52)).clamp(0.06, 1.);
                    let tail_end = ((finish - at) / taper).clamp(0.025, 1.);
                    let radius = (r0 + (r1 - r0) * u) * entrance.min(tail_end);
                    let lim = radius + 0.5;
                    let perp = delta - vector * u;
                    let d2 = perp.hypot2();
                    if d2 >= lim * lim {
                        *slot = (0, 0);
                        continue;
                    }
                    let d = d2.sqrt();
                    let mut amount = ((lim - d) / (1. + softness * radius)).clamp(0., 1.);
                    if brush.opacity_pressure > 0 {
                        amount *= op0 + (op1 - op0) * u;
                    }
                    if brush.grain != 0 {
                        amount *= 1. - (1. - super::stamp::paper_height(x, y)) * grain_scale;
                    }
                    let mix_f = match brush.tip {
                        Tip::OutlineLock => {
                            let outline_w = (radius * 0.22).clamp(1.25, 4.0);
                            let inner_r = (radius - outline_w).max(0.);
                            ((inner_r + 0.5 - d) / 1.2).clamp(0., 1.)
                        }
                        Tip::ShadeRibbon => {
                            let axis = ax0 + (ax1 - ax0) * u;
                            let axis_len = axis.hypot().max(1e-6);
                            let signed = perp.dot(axis) / axis_len;
                            let across = ((signed / radius.max(0.5)) * 0.5 + 0.5).clamp(0., 1.);
                            across * across * (3. - 2. * across)
                        }
                        _ => 0.,
                    };
                    *slot = (
                        (amount * gain).round() as u8,
                        (mix_f * 255.).round().clamp(0., 255.) as u8,
                    );
                }
                emit(y, rect.x0 as i32, span_out);
            }
        }
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_bends_curve_outside_straight_chord() {
        let brush = Brush {
            tip: Tip::Flick,
            diameter: 8,
            ..Brush::default()
        };
        let bounds = Rect::new(0., 0., 128., 128.);
        let mut ribbon = Ribbon::default();
        let mut grid = [0u8; 128 * 128];
        let mut paint = |y: i32, x: i32, row: &[u8]| {
            for (i, &v) in row.iter().enumerate() {
                let idx = y as usize * 128 + (x as usize + i);
                grid[idx] = grid[idx].max(v);
            }
        };
        ribbon
            .extend(brush, Sample::at((16., 40.).into(), 1.), bounds, &mut paint)
            .unwrap();
        ribbon
            .extend(brush, Sample::at((56., 40.).into(), 1.), bounds, &mut paint)
            .unwrap();
        ribbon
            .extend(brush, Sample::at((88., 72.).into(), 1.), bounds, &mut paint)
            .unwrap();
        // Along the curved arc from (56,40) -> (88,72), incoming horizontal tangent
        // keeps the stroke above the straight diagonal midpoint (72, 56).
        let straight_top = grid[49 * 128 + 72];
        let straight_bottom = grid[63 * 128 + 72];
        assert!(
            straight_top > straight_bottom,
            "expected Hermite curve to bow toward incoming tangent: top={straight_top}, bottom={straight_bottom}"
        );
    }
}
