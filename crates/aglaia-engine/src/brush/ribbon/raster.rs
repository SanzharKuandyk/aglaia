//! Rasterization of connected single- and dual-color ribbon segments.
use xilem::kurbo::{Point, Rect, Vec2};

use crate::config::TOOL_DIAMETER;

use super::super::{Brush, Quality, Tip, texture::paper_height};
use super::{
    Knot,
    dynamics::{ribbon_twist, strand_profile},
    fade_length,
};

// Each entry describes a whole continuous line in the bundle.
type Fiber = (f64, f64, f64);

pub(super) fn fibers(tip: Tip) -> &'static [Fiber] {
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

// The end taper decreases along the link. Its value at the start therefore
// bounds every later radius, including the half-pixel antialiasing fringe.
fn tail_outer(radius: f64, finish: f64, start: f64, taper: f64) -> f64 {
    radius * ((finish - start) / taper).clamp(0.025, 1.) + 0.5
}

pub(super) fn draw_link(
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
    let resolution = resolution.max(brush.diameter as f64 * 0.25).min(48.);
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
        let turn = a.turn + (b.turn - a.turn) * t;
        let radius = brush.radius(pressure, velocity);
        let center = if prev.is_some() && bend > 0.2 {
            hermite(a.sample.position, m0, b.sample.position, chord, t)
        } else {
            a.sample.position.lerp(b.sample.position, t)
        };
        let axis = a.axis + (b.axis - a.axis) * t;
        let profile = strand_profile(brush.tip, pressure, turn);
        (center, axis, radius, pressure, profile)
    };
    let mut start = envelope(0.);
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        let end = envelope(t);
        for &(offset, width, opacity) in fibers(brush.tip) {
            let point = |(center, axis, radius, _, prof): (
                Point,
                Vec2,
                f64,
                f64,
                super::dynamics::StrandProfile,
            )| {
                let effective = radius * prof.twist;
                (
                    center + axis * (effective * offset * prof.spread),
                    (effective * width * prof.swell).max(0.37),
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
        let taper = fade_length(brush);
        let outer = tail_outer(r0.max(r1), finish, self.at, taper);
        let rect = Rect::from_points(a, b)
            .inflate(outer, outer)
            .expand()
            .intersect(rect);
        if rect.area() == 0. {
            return;
        }
        // Wide directional brushes up to TOOL_DIAMETER plus step span; fall back to
        // a heap buffer if a curved wide segment ever exceeds the stack scratch width.
        let width = rect.width() as usize;
        let mut stack_row = [0u8; *TOOL_DIAMETER.end() as usize + 64];
        let mut heap_row;
        let row: &mut [u8] = if width <= stack_row.len() {
            &mut stack_row[..width]
        } else {
            heap_row = vec![0u8; width];
            &mut heap_row
        };
        let softness = 1. - brush.hardness as f64 / 100.;
        let gain = self.opacity * brush.opacity as f64 * 2.55;
        let grain_scale = f64::from(brush.grain) / 100.;
        let op0 = brush.opacity_factor(self.pressure.0).clamp(0.05, 1.);
        let op1 = brush.opacity_factor(self.pressure.1).clamp(0.05, 1.);
        let profile = |u: f64| {
            let at = self.at + self.length * u;
            let entrance = match brush.tip {
                Tip::Flick => (at / (taper * 0.45)).clamp(0.04, 1.),
                Tip::Lock | Tip::Silk | Tip::Shine => (at / (taper * 0.55)).clamp(0.08, 1.),
                _ => 1.,
            };
            let end = ((finish - at) / taper).clamp(0.025, 1.);
            let radius = (r0 + (r1 - r0) * u) * entrance.min(end);
            (radius + 0.5, 1. + softness * radius, op0 + (op1 - op0) * u)
        };
        // Most pixels of a wide, short segment project onto one of its
        // endpoints. Their pressure, taper and softness are constant.
        let start_profile = profile(0.);
        let end_profile = profile(1.);
        for y in rect.y0 as i32..rect.y1 as i32 {
            let span = &mut row[..width];
            for (i, value) in span.iter_mut().enumerate() {
                let x = rect.x0 as i32 + i as i32;
                let delta = Point::new(x as f64 + 0.5, y as f64 + 0.5) - a;
                let u = (delta.dot(vector) * inv).clamp(0., 1.);
                let (lim, feather, opacity_factor) = if u == 0. {
                    start_profile
                } else if u == 1. {
                    end_profile
                } else {
                    profile(u)
                };
                let d2 = (delta - vector * u).hypot2();
                if d2 >= lim * lim {
                    *value = 0;
                    continue;
                }
                let mut amount = ((lim - d2.sqrt()) / feather).clamp(0., 1.);
                if brush.opacity_pressure > 0 {
                    amount *= opacity_factor;
                }
                if brush.grain != 0 {
                    amount *= 1. - (1. - paper_height(x, y)) * grain_scale;
                }
                *value = (amount * gain).round() as u8;
            }
            emit(y, rect.x0 as i32, span)
        }
    }
}

pub(super) fn draw_link_dual(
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
    let resolution = resolution.max(brush.diameter as f64 * 0.25).min(48.);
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
        let turn = a.turn + (b.turn - a.turn) * t;
        let twist = ribbon_twist(brush.tip, turn);
        let radius = (brush.radius(pressure, velocity) * twist).max(0.5);
        let center = if prev.is_some() && bend > 0.2 {
            hermite(a.sample.position, m0, b.sample.position, chord, t)
        } else {
            a.sample.position.lerp(b.sample.position, t)
        };
        let axis = (a.axis + (b.axis - a.axis) * t).normalize();
        (center, axis, radius, pressure)
    };
    let mut start = envelope(0.);
    let mut stack_row = [(0u8, 0u8); *TOOL_DIAMETER.end() as usize + 64];
    let mut heap_row: Vec<(u8, u8)> = Vec::new();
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
        if rect.area() > 0. {
            let seg_at = a.length + span * (step - 1) as f64 / steps as f64;
            let seg_len = span / steps as f64;
            let outer = tail_outer(r0.max(r1), finish, seg_at, taper);
            let rect = Rect::from_points(p0, p1)
                .inflate(outer, outer)
                .expand()
                .intersect(rect);
            if rect.area() == 0. {
                start = end;
                continue;
            }
            let width = rect.width() as usize;
            let row: &mut [(u8, u8)] = if width <= stack_row.len() {
                &mut stack_row[..width]
            } else {
                if heap_row.len() < width {
                    heap_row.resize(width, (0, 0));
                }
                &mut heap_row[..width]
            };
            let grain_scale = f64::from(brush.grain) / 100.;
            let op0 = brush.opacity_factor(pr0).clamp(0.05, 1.);
            let op1 = brush.opacity_factor(pr1).clamp(0.05, 1.);
            let profile = |u: f64| {
                let at = seg_at + seg_len * u;
                let entrance = (at / (taper * 0.52)).clamp(0.06, 1.);
                let tail_end = ((finish - at) / taper).clamp(0.025, 1.);
                let radius = (r0 + (r1 - r0) * u) * entrance.min(tail_end);
                let axis = ax0 + (ax1 - ax0) * u;
                let axis_len = if brush.tip == Tip::ShadeRibbon {
                    axis.hypot().max(1e-6)
                } else {
                    1.
                };
                (
                    radius,
                    1. + softness * radius,
                    op0 + (op1 - op0) * u,
                    axis,
                    axis_len,
                )
            };
            let start_profile = profile(0.);
            let end_profile = profile(1.);
            for y in rect.y0 as i32..rect.y1 as i32 {
                let span_out = &mut row[..rect.width() as usize];
                for (i, slot) in span_out.iter_mut().enumerate() {
                    let x = rect.x0 as i32 + i as i32;
                    let delta = Point::new(x as f64 + 0.5, y as f64 + 0.5) - p0;
                    let u = (delta.dot(vector) * inv).clamp(0., 1.);
                    let (radius, feather, opacity_factor, axis, axis_len) = if u == 0. {
                        start_profile
                    } else if u == 1. {
                        end_profile
                    } else {
                        profile(u)
                    };
                    let lim = radius + 0.5;
                    let perp = delta - vector * u;
                    let d2 = perp.hypot2();
                    if d2 >= lim * lim {
                        *slot = (0, 0);
                        continue;
                    }
                    let d = d2.sqrt();
                    let mut amount = ((lim - d) / feather).clamp(0., 1.);
                    if brush.opacity_pressure > 0 {
                        amount *= opacity_factor;
                    }
                    if brush.grain != 0 {
                        amount *= 1. - (1. - paper_height(x, y)) * grain_scale;
                    }
                    let mix_f = match brush.tip {
                        Tip::OutlineLock => {
                            let outline_w = (radius * 0.22).clamp(1.25, 4.0);
                            let inner_r = (radius - outline_w).max(0.);
                            ((inner_r + 0.5 - d) / 1.2).clamp(0., 1.)
                        }
                        Tip::ShadeRibbon => {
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
