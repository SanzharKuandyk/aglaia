//! Coverage, brush tip shapes, tilt/velocity dynamics and spacing are
//! independent of the document and undo system.
use std::f64::consts::FRAC_PI_4;

use xilem::kurbo::{Point, Rect, Vec2};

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

fn dab_hash(seed: u32) -> f64 {
    let x = seed.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((x >> ((x >> 28).wrapping_add(4))) ^ x).wrapping_mul(277803737);
    f64::from((w ^ (w >> 22)) >> 8) / f64::from((1u32 << 24) - 1)
}

/// Deterministic warm/cool & value jitter per dab for organic painterly brushwork.
pub(crate) fn jitter_ink(ink: [u8; 4], strength: u8, seed: u32) -> [u8; 4] {
    if strength == 0 || ink[3] == 0 {
        return ink;
    }
    let scale = f64::from(strength) / 100.;
    let warm = (dab_hash(seed ^ 0x9E37_79B9) - 0.5) * 34. * scale;
    let tint = (dab_hash(seed ^ 0x85EB_CA6B) - 0.5) * 20. * scale;
    let value = (dab_hash(seed ^ 0xC2B2_AE35) - 0.5) * 24. * scale;
    [
        (f64::from(ink[0]) + warm + value).round().clamp(0., 255.) as u8,
        (f64::from(ink[1]) + tint + value).round().clamp(0., 255.) as u8,
        (f64::from(ink[2]) - warm + value).round().clamp(0., 255.) as u8,
        ink[3],
    ]
}

struct Stamp {
    brush: Brush,
    radius: f64,
    pressure: f64,
    tilt: f64,
    velocity: f64,
    cos: f64,
    sin: f64,
}

/// A streamed stamp can rely on the previous solid core. Inside a packet,
/// adjacent stamps share the work according to the nearest center instead.
#[derive(Clone, Copy)]
pub(crate) enum Neighbors {
    Stream,
    Packet { next: Option<Sample> },
}

/// Metadata emitted alongside each dab so the stroke engine can perform wet
/// color pickup, color jitter and accumulative flow without duplicating geometry.
#[derive(Clone, Copy)]
pub(crate) struct Dab {
    pub center: Point,
    pub radius: f64,
    pub pressure: f64,
    pub seed: u32,
}

pub(crate) enum SpanStep<'a> {
    Dab(Dab),
    Row { y: i32, x: i32, alpha: &'a [u8] },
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

// Pressure response curves: exponents > 1.0 soften light touches so sketching
// and shading ramp up smoothly instead of jumping straight into dark mid-tones.
const OPACITY_PRESSURE_GAMMA: f64 = 1.55;
const SIZE_PRESSURE_GAMMA: f64 = 1.25;
const NIB_PRESSURE_GAMMA: f64 = 1.50;
const MIN_RADIUS_PX: f64 = 0.4;

// Paper grain contact response for dry media (graphite & pastel).
// At light pressure only the highest paper peaks catch pigment; pressing harder
// fills deeper into the tooth and lifts overall pigment density.
const PENCIL_CONTACT_BASE: f64 = 0.38;
const PENCIL_CONTACT_PRESSURE_GAIN: f64 = 1.15;
const PENCIL_TOOTH_DEPTH: f64 = 1.65;
const PENCIL_DENSITY_FLOOR: f64 = 0.14;
const PASTEL_CONTACT_BASE: f64 = 0.40;
const PASTEL_CONTACT_PRESSURE_GAIN: f64 = 1.10;
const PASTEL_RELIEF_DEPTH: f64 = 1.85;

// Brush geometry and dynamic response tuning constants.
const TILT_THRESHOLD: f64 = 0.05;
const TILT_STRETCH_MAX: f64 = 1.45;
const TILT_SQUEEZE_MAX: f64 = 0.32;
const TILT_SQUEEZE_FLOOR: f64 = 0.45;
const TILT_SOFTNESS_BOOST: f64 = 0.28;
pub(crate) const FLAT_MAJOR_RATIO: f64 = 0.86;
pub(crate) const FLAT_MINOR_RATIO: f64 = 0.31;
pub(crate) const WEDGE_HARD_OFFSET: f64 = 0.28;
pub(crate) const WEDGE_ALONG_RATIO: f64 = 0.62;
const VELOCITY_REFERENCE_PX_MS: f64 = 2.2;
const VELOCITY_TAPER_MAX: f64 = 0.55;
const SCATTER_RADIUS_RATIO: f64 = 0.75;

// Seeded bristle offsets, relative half-widths and intensities across a bristle brush.
pub(crate) const BRISTLES: [(f64, f64, f64); 9] = [
    (-0.78, 0.14, 0.72),
    (-0.56, 0.17, 0.94),
    (-0.37, 0.13, 0.80),
    (-0.18, 0.19, 1.00),
    (0.02, 0.16, 0.96),
    (0.21, 0.18, 0.98),
    (0.41, 0.14, 0.88),
    (0.60, 0.16, 0.91),
    (0.80, 0.12, 0.68),
];

impl Stamp {
    fn is_isotropic(&self) -> bool {
        !matches!(self.brush.tip, Tip::Flat | Tip::Bristle | Tip::Wedge)
            && self.brush.roundness >= 100
            && !(self.brush.tilt_shading > 0 && self.tilt > TILT_THRESHOLD)
    }

    fn outer_radius(&self) -> f64 {
        let tilt_stretch = if self.brush.tilt_shading > 0 && self.tilt > TILT_THRESHOLD {
            1. + TILT_STRETCH_MAX * self.tilt * f64::from(self.brush.tilt_shading) / 100.
        } else {
            1.
        };
        self.radius * tilt_stretch + 0.5
    }

    fn coverage(&self, dx: f64, dy: f64, x: i32, y: i32) -> u8 {
        let r = self.radius;
        let b = self.brush;
        let tilt_amount = if b.tilt_shading > 0 {
            self.tilt * f64::from(b.tilt_shading) / 100.
        } else {
            0.
        };
        // Rotate into local (along, across) frame for oriented tips and tilt ellipses.
        let along = dx * self.cos + dy * self.sin;
        let across = -dx * self.sin + dy * self.cos;
        let roundness = (f64::from(b.roundness) / 100.).clamp(0.15, 1.);
        let (ex, ey) = if tilt_amount > 0.02 {
            let stretch = 1. + TILT_STRETCH_MAX * tilt_amount;
            let squeeze = (1. - TILT_SQUEEZE_MAX * tilt_amount).max(TILT_SQUEEZE_FLOOR);
            let minor = if matches!(b.tip, Tip::Flat | Tip::Bristle | Tip::Wedge) {
                stretch
            } else {
                stretch * roundness
            };
            (along / minor, across / squeeze)
        } else if !matches!(b.tip, Tip::Flat | Tip::Bristle | Tip::Wedge) && roundness < 1. {
            (along / roundness, across)
        } else {
            (along, across)
        };
        let d2 = ex * ex + ey * ey;
        if d2 > (r + 0.5) * (r + 0.5) {
            return 0;
        }
        let d = d2.sqrt();
        let softness =
            (1. - b.hardness as f64 / 100. + tilt_amount * TILT_SOFTNESS_BOOST).clamp(0., 1.);
        let mut k = match b.tip {
            Tip::Air | Tip::Blender => {
                let falloff = (1. - d2 / (r * r)).max(0.);
                falloff * (1. - softness + softness * falloff)
            }
            Tip::Flat => {
                // Chisel width spans across the stroke so flat drags lay a broad, crisp ribbon.
                let major = across.abs();
                let minor = along.abs();
                ((r * FLAT_MAJOR_RATIO - major).min(r * FLAT_MINOR_RATIO * roundness - minor) + 0.5)
                    / (1. + r * 0.33 * softness)
            }
            Tip::Wedge => {
                // Asymmetric crease/fold profile: razor-crisp on +across,
                // creamy feathered roll-off across -across for cloth folds and shadows.
                let hard_edge = r * WEDGE_HARD_OFFSET;
                let hard_side = (hard_edge - across + 0.5).clamp(0., 1.);
                let soft_span = (r * (0.45 + 0.78 * softness)).max(1.);
                let soft_t = ((across + soft_span) / (hard_edge + soft_span)).clamp(0., 1.);
                let soft_side = soft_t * (0.35 + 0.65 * soft_t);
                let along_env = ((r * WEDGE_ALONG_RATIO * roundness - along.abs() + 0.5)
                    / (1. + r * 0.28 * softness))
                    .clamp(0., 1.);
                hard_side * soft_side * along_env
            }
            Tip::Bristle => {
                let length_falloff = ((r * 0.72 * roundness - along.abs() + 0.5)
                    / (1. + r * 0.4 * softness))
                    .clamp(0., 1.);
                if length_falloff <= 0. {
                    0.
                } else {
                    let norm_across = across / r.max(0.5);
                    let mut peak = 0.0_f64;
                    for &(offset, half_w, weight) in &BRISTLES {
                        let dist = (norm_across - offset).abs();
                        let ridge = ((half_w - dist) / (half_w * (0.45 + 0.55 * softness) + 0.04))
                            .clamp(0., 1.)
                            * weight;
                        peak = peak.max(ridge);
                    }
                    // Keep the bristle core cohesive while preserving fibrous ridges.
                    let body = ((r * 0.88 - across.abs() + 0.5) / (1. + r * 0.35 * softness))
                        .clamp(0., 1.);
                    length_falloff * (0.35 * body + 0.65 * peak)
                }
            }
            _ => (r + 0.5 - d) / (1. + r * softness),
        }
        .clamp(0., 1.);

        if b.grain > 0 && k > 0. {
            let tooth = paper(x, y);
            let texture = if b.tip == Tip::Pencil {
                let fibers = paper((2 * x + y).div_euclid(7), y - x.div_euclid(3));
                let tooth = 0.74 * tooth + 0.26 * fibers;
                let contact = (PENCIL_CONTACT_BASE + PENCIL_CONTACT_PRESSURE_GAIN * self.pressure
                    - tooth * PENCIL_TOOTH_DEPTH)
                    .clamp(0., 1.);
                let density = PENCIL_DENSITY_FLOOR + (1. - PENCIL_DENSITY_FLOOR) * self.pressure;
                contact * density
            } else if b.tip == Tip::Pastel {
                // Scattered pigment on rough paper. Keep all noise in page coordinates.
                let clusters = paper(x.div_euclid(4), y.div_euclid(3));
                let drag = paper((x + y).div_euclid(8), (x - y).div_euclid(2));
                let relief = 0.43 * tooth + 0.34 * clusters + 0.23 * drag;
                let contact = (PASTEL_CONTACT_BASE + PASTEL_CONTACT_PRESSURE_GAIN * self.pressure
                    - relief * PASTEL_RELIEF_DEPTH)
                    .clamp(0., 1.);
                contact * contact * (3. - 2. * contact)
            } else {
                1. - tooth
            };
            k *= 1. - (1. - texture) * b.grain as f64 / 100.;
        }

        // Tilt side-shading lowers density gently like graphite held at an angle.
        if tilt_amount > 0.02 {
            k *= 1. - 0.42 * tilt_amount;
        }
        // Independent soft-start pressure-to-opacity curve.
        k *= b.opacity_factor(self.pressure);
        // Fast sweeps dry out textured brushes subtly.
        if b.velocity_taper > 0 && b.grain > 0 && self.velocity > 0. {
            let speed = (self.velocity / 2.2).clamp(0., 1.);
            k *= 1. - 0.32 * speed * f64::from(b.velocity_taper) / 100.;
        }

        let scale = if b.flow < 100 && !b.is_wet() {
            f64::from(b.flow) * 2.55
        } else {
            f64::from(b.opacity) * 2.55
        };
        let raw = k * scale;
        // Break up 8-bit banding on soft brush falloffs without altering solid cores.
        if (b.hardness < 80 || matches!(b.tip, Tip::Air | Tip::Wash | Tip::Blender | Tip::Wedge))
            && raw > 0.
            && raw < 254.5
        {
            const BAYER: [f64; 16] = [
                0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.,
            ];
            let dither = BAYER[((y & 3) * 4 + (x & 3)) as usize] / 16. - 0.5;
            (raw + dither * 0.75).round().clamp(0., 255.) as u8
        } else {
            raw.round().clamp(0., 255.) as u8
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
        let outer = self.outer_radius();
        let left = ((point.x - outer).floor() as i32).max(bounds.x0 as i32);
        let right = ((point.x + outer).ceil() as i32).min(bounds.x1 as i32);
        if left >= right {
            return;
        }
        let top = ((point.y - outer).floor() as i32).max(bounds.y0 as i32);
        let bottom = ((point.y + outer).ceil() as i32).min(bounds.y1 as i32);
        // Accommodate tilt-stretched diameters up to 2.5x TOOL_DIAMETER.
        let mut row = [0; *TOOL_DIAMETER.end() as usize * 3 + 4];
        let isotropic = self.is_isotropic() && !self.brush.uses_flow() && self.brush.scatter == 0;
        let core = self.radius * f64::from(self.brush.hardness) / 100. - 0.5;
        let radial = previous.filter(|_| isotropic);
        let bisector = radial.map(|p| Bisector::between(p, point));
        let (previous, following) = match neighbors {
            Neighbors::Stream => (
                radial.filter(|_| core >= 4. && !matches!(self.brush.tip, Tip::Air | Tip::Blender)),
                None,
            ),
            Neighbors::Packet { next } => {
                let split = next
                    .filter(|s| s.pressure == self.pressure && isotropic)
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
                let end = end.min(start + row.len() as i32);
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
    /// Smooth pressure-to-opacity multiplier in `[0.0, 1.0]`.
    pub(crate) fn opacity_factor(self, pressure: f64) -> f64 {
        if self.opacity_pressure == 0 {
            return 1.;
        }
        let amount = f64::from(self.opacity_pressure) / 100.;
        let curved = pressure.clamp(0., 1.).powf(OPACITY_PRESSURE_GAMMA);
        1. - amount * (1. - curved)
    }

    /// Maximum accumulated alpha (0–255) permitted for a dab at `pressure`.
    /// Prevents flow-accumulating brushes from saturating to full opacity on a
    /// single feather-light pass.
    pub(crate) fn pressure_alpha_ceiling(self, pressure: f64) -> u8 {
        let base = f64::from(self.opacity) * 2.55;
        (base * self.opacity_factor(pressure))
            .round()
            .clamp(0., 255.) as u8
    }

    pub(crate) fn radius(self, pressure: f64, velocity: f64) -> f64 {
        let pressure = pressure.clamp(0., 1.);
        let gamma = if self.tip == Tip::Nib {
            NIB_PRESSURE_GAMMA
        } else {
            SIZE_PRESSURE_GAMMA
        };
        let curve = pressure.powf(gamma);
        let speed_factor = if self.velocity_taper > 0 && velocity > 0. {
            let speed = (velocity / VELOCITY_REFERENCE_PX_MS).clamp(0., 1.);
            1. - VELOCITY_TAPER_MAX * speed * f64::from(self.velocity_taper) / 100.
        } else {
            1.
        };
        (self.diameter.min(*TOOL_DIAMETER.end()) as f64
            * 0.5
            * (1. - self.sensitivity as f64 / 100. * (1. - curve))
            * speed_factor)
            .max(MIN_RADIUS_PX)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spans(
        self,
        from: Option<Sample>,
        to: Sample,
        neighbors: Neighbors,
        bounds: Rect,
        heading: &mut Option<Vec2>,
        dab_counter: &mut u32,
        mut emit: impl FnMut(SpanStep<'_>),
    ) {
        let mut previous = from
            .filter(|p| p.pressure == to.pressure)
            .map(|p| p.position);
        let from = from.unwrap_or(to);
        let delta = to.position - from.position;
        let distance = delta.hypot();
        if distance > 0.25 {
            let dir = delta / distance;
            *heading = Some(match *heading {
                Some(prev) => {
                    let mixed = prev * 0.65 + dir * 0.35;
                    if mixed.hypot2() > 1e-8 {
                        mixed.normalize()
                    } else {
                        dir
                    }
                }
                None => dir,
            });
        }
        let spacing: f64 = match self.quality {
            Quality::Fast => 0.62,
            Quality::Balanced => 0.32,
            Quality::Fine => 0.14,
        };
        let spacing = if self.is_wet() || self.flow < 100 || self.tip == Tip::Wedge {
            spacing.min(0.24)
        } else {
            spacing
        };
        let min_r = self
            .radius(from.pressure, from.velocity)
            .min(self.radius(to.pressure, to.velocity));
        let interval = (min_r * spacing).max(0.5);
        // The previous segment already deposited its final stamp. A tap
        // and a stationary change in pressure still need one stamp each.
        let steps = ((distance / interval).ceil() as usize).max(1);
        let base_angle = if self.angle > 0 {
            f64::from(self.angle).to_radians()
        } else {
            heading.map_or(FRAC_PI_4, |h| h.atan2())
        };
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let pressure = (from.pressure + (to.pressure - from.pressure) * t).clamp(0., 1.);
            let tilt = (from.tilt + (to.tilt - from.tilt) * t).clamp(0., 1.);
            let velocity = (from.velocity + (to.velocity - from.velocity) * t).max(0.);
            let azimuth = if self.angle > 0 {
                base_angle
            } else if tilt > 0.08 {
                from.azimuth + (to.azimuth - from.azimuth) * t
            } else {
                base_angle
            };
            let seed = *dab_counter;
            *dab_counter = dab_counter.wrapping_add(1);
            let mut radius = self.radius(pressure, velocity);
            let mut point = from.position.lerp(to.position, t);
            let mut angle = azimuth;
            if self.scatter > 0 {
                let s = f64::from(self.scatter) / 100.;
                let jitter_angle =
                    dab_hash(seed.wrapping_mul(3) ^ 0xA5A5_1234) * std::f64::consts::TAU;
                let jitter_dist = dab_hash(seed.wrapping_mul(7) ^ 0x5A5A_5678)
                    * radius
                    * SCATTER_RADIUS_RATIO
                    * s;
                point += Vec2::from_angle(jitter_angle) * jitter_dist;
                radius = (radius * (1. + (dab_hash(seed ^ 0x3C6E_F372) - 0.5) * 0.35 * s)).max(0.4);
                angle += (dab_hash(seed ^ 0x1F83_D9AB) - 0.5) * 1.4 * s;
            }
            let (sin, cos) = angle.sin_cos();
            let stamp = Stamp {
                brush: self,
                radius,
                pressure,
                tilt,
                velocity,
                cos,
                sin,
            };
            emit(SpanStep::Dab(Dab {
                center: point,
                radius,
                pressure,
                seed,
            }));
            stamp.rows(point, previous, neighbors, bounds, &mut |y, x, alpha| {
                emit(SpanStep::Row { y, x, alpha });
            });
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
            Tip::Bristle,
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
            let (sin, cos) = FRAC_PI_4.sin_cos();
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
                    radius: brush.radius(p, 0.),
                    tilt: 0.,
                    velocity: 0.,
                    cos,
                    sin,
                };
                let current = Sample::at(point, p);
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
                        let i = ((y + 64) * 128 + x + 64) as usize;
                        reference[i] = reference[i].max(a);
                    }
                }
                previous = Some(current);
            }
            assert_eq!(actual, reference, "tip {tip:?}");
        }
    }

    #[test]
    fn tilt_shading_stretches_footprint_and_velocity_tapers_radius() {
        let brush = Brush {
            tip: Tip::Pencil,
            diameter: 40,
            tilt_shading: 100,
            velocity_taper: 100,
            ..Brush::default()
        };
        assert!(brush.radius(1., 2.2) < brush.radius(1., 0.) * 0.55);
        let upright = Stamp {
            brush,
            radius: 20.,
            pressure: 1.,
            tilt: 0.,
            velocity: 0.,
            cos: 1.,
            sin: 0.,
        };
        let tilted = Stamp {
            tilt: 0.9,
            ..upright
        };
        // Along the azimuth axis (x = 30), upright misses while tilted covers.
        assert_eq!(upright.coverage(30., 0., 30, 0), 0);
        assert!(tilted.coverage(30., 0., 30, 0) > 0);
    }

    #[test]
    fn flat_follows_stroke_direction_and_jitter_shifts_ink() {
        let flat = Brush {
            tip: Tip::Flat,
            diameter: 40,
            hardness: 100,
            ..Brush::default()
        };
        let horiz = Stamp {
            brush: flat,
            radius: 20.,
            pressure: 1.,
            tilt: 0.,
            velocity: 0.,
            cos: 1.,
            sin: 0.,
        };
        let vert = Stamp {
            cos: 0.,
            sin: 1.,
            ..horiz
        };
        // A horizontal stroke makes a thin bar along Y and wide along X, and vice versa.
        assert_eq!(horiz.coverage(15., 0., 15, 0), 0);
        assert!(horiz.coverage(0., 15., 0, 15) > 0);
        assert!(vert.coverage(15., 0., 15, 0) > 0);
        assert_eq!(vert.coverage(0., 15., 0, 15), 0);

        let base = [120, 140, 160, 255];
        let shifted = jitter_ink(base, 80, 42);
        assert_ne!(shifted, base);
        assert_eq!(shifted[3], 255);
    }
}
