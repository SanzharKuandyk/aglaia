//! Coverage, brush tip shapes, tilt/velocity dynamics and spacing are
//! independent of the document and undo system.
use std::f64::consts::FRAC_PI_4;

use xilem::kurbo::{Point, Rect, Vec2};

use crate::config::TOOL_DIAMETER;

use super::{Brush, Quality, Sample, Tip, lerp_angle};

#[inline(always)]
fn cell_hash(x: i32, y: i32) -> f64 {
    let seed = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663);
    let value = (seed ^ (seed >> 11)).wrapping_mul(2654435761);
    f64::from(value >> 24) * (1. / 255.)
}

/// Bilinear smoothstep value noise on a `1 << shift` pixel lattice.
#[inline(always)]
fn smooth_noise(x: i32, y: i32, shift: u32) -> f64 {
    let mask = (1i32 << shift) - 1;
    let inv = 1. / f64::from(1u32 << shift);
    let gx = x >> shift;
    let gy = y >> shift;
    let fx = f64::from(x & mask) * inv;
    let fy = f64::from(y & mask) * inv;
    let ux = fx * fx * (3. - 2. * fx);
    let uy = fy * fy * (3. - 2. * fy);
    let n00 = cell_hash(gx, gy);
    let n10 = cell_hash(gx + 1, gy);
    let n01 = cell_hash(gx, gy + 1);
    let n11 = cell_hash(gx + 1, gy + 1);
    let top = n00 + (n10 - n00) * ux;
    let bot = n01 + (n11 - n01) * ux;
    top + (bot - top) * uy
}

/// Continuous paper heightmap in `[0.0, 1.0]` (`1.0` = raised peak, `0.0` = valley).
/// Combines smooth organic paper bumps (4 px and 2 px) with subtle micro-tooth.
#[inline(always)]
pub(super) fn paper_height(x: i32, y: i32) -> f64 {
    let raw = 0.50 * smooth_noise(x, y, 2)
        + 0.32 * smooth_noise(x + 17, y - 11, 1)
        + 0.18 * cell_hash(x, y);
    ((raw - 0.18) * (1. / 0.64)).clamp(0., 1.)
}

/// Fine graphite tooth for small tips, blending into the broader paper texture
/// as the nominal brush diameter grows. The pattern stays fixed on the paper.
#[inline(always)]
fn pencil_height(x: i32, y: i32, fine_mix: f64) -> f64 {
    if fine_mix == 0. {
        return paper_height(x, y);
    }
    let raw = 0.28 * smooth_noise(x + 17, y - 11, 1) + 0.72 * cell_hash(x, y);
    let fine = ((raw - 0.12) * (1. / 0.76)).clamp(0., 1.);
    if fine_mix == 1. {
        return fine;
    }
    let coarse = paper_height(x, y);
    coarse + (fine - coarse) * fine_mix
}

/// Coarser cold-press heightmap (8 px, 4 px, 2 px) for chalk and pastel media.
#[inline(always)]
fn pastel_height(x: i32, y: i32) -> f64 {
    let raw = 0.42 * smooth_noise(x, y, 3)
        + 0.38 * smooth_noise(x + 17, y - 11, 2)
        + 0.20 * smooth_noise(x - 7, y + 23, 1);
    ((raw - 0.18) * (1. / 0.64)).clamp(0., 1.)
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
    cos: f64,
    sin: f64,
    outer_r: f64,
    outer_r2: f64,
    inv_r2: f64,
    roundness: f64,
    softness: f64,
    inv_soft_denom: f64,
    inv_ex: f64,
    inv_ey: f64,
    isotropic_circle: bool,
    gain: f64,
    grain_scale: f64,
    fine_tooth: f64,
    contact_reach: f64,
    dither: bool,
}

/// Coverage parameters of the previous isotropic dab, used to establish when
/// the nearest-center and covered-interior optimizations are valid.
#[derive(Clone, Copy)]
pub(crate) struct PreviousStamp {
    center: Point,
    radius: f64,
    pressure: f64,
    gain: f64,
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

// Physical heightmap contact for dry media (graphite, charcoal and pastel):
// light pressure grazes raised paper peaks (leaving deep valleys clean), while
// heavier pressure reaches deeper into the paper tooth.
const DRY_CONTACT_FLOOR: f64 = 0.20;
const MAX_TOOTH_DEPTH: f64 = 0.85;
const TOOTH_TRANSITION: f64 = 0.22;
const PENCIL_TOOTH_TRANSITION: f64 = 0.32;
const FINE_TOOTH_DIAMETER: f64 = 8.;
const COARSE_TOOTH_DIAMETER: f64 = 24.;
const PENCIL_SPACING_RADIUS_FRACTION: f64 = 0.20;

// Stylus tilt (0 = vertical, 1 = flat) stays a focused upright point through a
// normal sketching grip (~42° from vertical), then opens smoothly into side shading.
const TILT_SHADING_START: f64 = 0.46;
const TILT_STRETCH_MAX: f64 = 1.65;
const TILT_SQUEEZE_MAX: f64 = 0.30;
const TILT_SQUEEZE_FLOOR: f64 = 0.45;
const TILT_SOFTNESS_BOOST: f64 = 0.25;
pub(crate) const FLAT_MAJOR_RATIO: f64 = 0.86;
pub(crate) const FLAT_MINOR_RATIO: f64 = 0.31;
pub(crate) const WEDGE_HARD_OFFSET: f64 = 0.28;
pub(crate) const WEDGE_ALONG_RATIO: f64 = 0.62;
const VELOCITY_REFERENCE_PX_MS: f64 = 2.2;
const VELOCITY_TAPER_MAX: f64 = 0.55;
const SCATTER_RADIUS_RATIO: f64 = 0.75;

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(crate) fn tilt_shading_amount(tilt: f64, strength: f64) -> f64 {
    let engaged = (tilt - TILT_SHADING_START) / (1. - TILT_SHADING_START);
    smoothstep(engaged) * strength.clamp(0., 1.)
}

/// Scale along and across the stylus azimuth, shared by stamps and cursors.
pub(crate) fn tilt_shading_axes(amount: f64) -> Vec2 {
    Vec2::new(
        1. + TILT_STRETCH_MAX * amount,
        (1. - TILT_SQUEEZE_MAX * amount).max(TILT_SQUEEZE_FLOOR),
    )
}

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
    fn new(
        brush: Brush,
        radius: f64,
        pressure: f64,
        tilt: f64,
        velocity: f64,
        cos: f64,
        sin: f64,
    ) -> Self {
        let tilt_amount = tilt_shading_amount(tilt, f64::from(brush.tilt_shading) / 100.);
        let axes = tilt_shading_axes(tilt_amount);
        let roundness = (f64::from(brush.roundness) / 100.).clamp(0.15, 1.);
        let oriented = matches!(brush.tip, Tip::Flat | Tip::Bristle | Tip::Wedge);
        let scale_x = if oriented { axes.x } else { axes.x * roundness };
        let isotropic_circle = !oriented && roundness == 1. && tilt_amount == 0.;
        let softness = (1. - f64::from(brush.hardness) / 100. + tilt_amount * TILT_SOFTNESS_BOOST)
            .clamp(0., 1.);
        let scale = if brush.flow < 100 && !brush.is_wet() {
            f64::from(brush.flow) * 2.55
        } else {
            f64::from(brush.opacity) * 2.55
        };
        let mut gain = scale * brush.opacity_factor(pressure);
        if tilt_amount > 0. {
            gain *= 1. - 0.35 * tilt_amount;
        }
        if brush.velocity_taper > 0 && brush.grain > 0 && velocity > 0. {
            let speed = (velocity / VELOCITY_REFERENCE_PX_MS).clamp(0., 1.);
            gain *= 1. - 0.32 * speed * f64::from(brush.velocity_taper) / 100.;
        }
        // Tilting a pencil spreads force over a wider lead face, exposing more paper tooth.
        let contact_reach =
            (DRY_CONTACT_FLOOR + (1. - DRY_CONTACT_FLOOR) * pressure) * (1. - 0.35 * tilt_amount);
        Self {
            brush,
            radius,
            pressure,
            cos,
            sin,
            outer_r: radius * axes.x + 0.5,
            outer_r2: (radius + 0.5) * (radius + 0.5),
            inv_r2: (radius * radius).max(1e-9).recip(),
            roundness,
            softness,
            inv_soft_denom: (1. + radius * softness).recip(),
            inv_ex: scale_x.recip(),
            inv_ey: axes.y.recip(),
            isotropic_circle,
            gain,
            grain_scale: f64::from(brush.grain) / 100.,
            fine_tooth: ((COARSE_TOOTH_DIAMETER - f64::from(brush.diameter))
                / (COARSE_TOOTH_DIAMETER - FINE_TOOTH_DIAMETER))
                .clamp(0., 1.),
            contact_reach,
            dither: brush.hardness < 80
                || matches!(brush.tip, Tip::Air | Tip::Wash | Tip::Blender | Tip::Wedge),
        }
    }

    fn matching_previous_center(&self, previous: PreviousStamp) -> Option<Point> {
        (self.isotropic_circle
            && previous.pressure == self.pressure
            && previous.radius == self.radius
            && previous.gain == self.gain)
            .then_some(previous.center)
    }

    fn previous_stamp(&self, center: Point) -> Option<PreviousStamp> {
        self.isotropic_circle.then_some(PreviousStamp {
            center,
            radius: self.radius,
            pressure: self.pressure,
            gain: self.gain,
        })
    }

    #[inline(always)]
    fn coverage(&self, dx: f64, dy: f64, x: i32, y: i32) -> u8 {
        let r = self.radius;
        let b = self.brush;
        let (along, across, d2) = if self.isotropic_circle {
            let d2 = dx * dx + dy * dy;
            if d2 > self.outer_r2 {
                return 0;
            }
            (dx, dy, d2)
        } else {
            let along = dx * self.cos + dy * self.sin;
            let across = -dx * self.sin + dy * self.cos;
            let ex = along * self.inv_ex;
            let ey = across * self.inv_ey;
            let d2 = ex * ex + ey * ey;
            if d2 > self.outer_r2 {
                return 0;
            }
            (along, across, d2)
        };
        let softness = self.softness;
        let roundness = self.roundness;
        let mut k = match b.tip {
            Tip::Air | Tip::Blender => {
                let falloff = (1. - d2 * self.inv_r2).max(0.);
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
                    let soft_k = 0.45 + 0.55 * softness;
                    let mut peak = 0.0_f64;
                    for &(offset, half_w, weight) in &BRISTLES {
                        let dist = (norm_across - offset).abs();
                        if dist < half_w {
                            let ridge =
                                ((half_w - dist) / (half_w * soft_k + 0.04)).min(1.) * weight;
                            peak = peak.max(ridge);
                        }
                    }
                    // Keep the bristle core cohesive while preserving fibrous ridges.
                    let body = ((r * 0.88 - across.abs() + 0.5) / (1. + r * 0.35 * softness))
                        .clamp(0., 1.);
                    length_falloff * (0.35 * body + 0.65 * peak)
                }
            }
            _ => (r + 0.5 - d2.sqrt()) * self.inv_soft_denom,
        }
        .clamp(0., 1.);
        if k <= 0. {
            return 0;
        }

        if b.grain > 0 {
            let height = match b.tip {
                Tip::Pencil => pencil_height(x, y, self.fine_tooth),
                Tip::Pastel => pastel_height(x, y),
                _ => paper_height(x, y),
            };
            if matches!(b.tip, Tip::Pencil | Tip::Pastel) {
                // Graphite and pastel only transfer where local pressure reaches past
                // the paper valley depth, naturally breaking up light touches and edges.
                let depth = (1. - height) * self.grain_scale * MAX_TOOTH_DEPTH;
                let reach = k * self.contact_reach;
                let contact = if b.tip == Tip::Pencil {
                    // A gradual contact band preserves faint deposits around the
                    // edge of paper valleys while deep valleys remain clean.
                    smoothstep((reach - depth) / PENCIL_TOOTH_TRANSITION + 0.5)
                } else {
                    ((reach - depth) * (1. / TOOTH_TRANSITION)).clamp(0., 1.)
                };
                k *= contact;
            } else {
                k *= 1. - (1. - height) * self.grain_scale;
            }
        }

        let raw = k * self.gain;
        // Break up 8-bit banding on soft brush falloffs without altering solid cores.
        if self.dither && raw > 0. && raw < 254.5 {
            const BAYER: [f64; 16] = [
                0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.,
            ];
            let dither = BAYER[((y & 3) * 4 + (x & 3)) as usize] * (1. / 16.) - 0.5;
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
        let outer = self.outer_r;
        let left = ((point.x - outer).floor() as i32).max(bounds.x0 as i32);
        let right = ((point.x + outer).ceil() as i32).min(bounds.x1 as i32);
        if left >= right {
            return;
        }
        let top = ((point.y - outer).floor() as i32).max(bounds.y0 as i32);
        let bottom = ((point.y + outer).ceil() as i32).min(bounds.y1 as i32);
        // Accommodate tilt-stretched diameters up to 2.5x TOOL_DIAMETER.
        let mut row = [0; *TOOL_DIAMETER.end() as usize * 3 + 4];
        let isotropic = self.isotropic_circle && !self.brush.uses_flow() && self.brush.scatter == 0;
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
                    .filter(|s| {
                        let next_stamp = Stamp::new(
                            self.brush,
                            self.brush.radius(s.pressure, s.velocity),
                            s.pressure,
                            s.tilt,
                            s.velocity,
                            self.cos,
                            self.sin,
                        );
                        next_stamp.isotropic_circle
                            && next_stamp.radius == self.radius
                            && next_stamp.gain == self.gain
                    })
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
        _neighbors: Neighbors,
        bounds: Rect,
        heading: &mut Option<Vec2>,
        dab_counter: &mut u32,
        spacing_carry: &mut f64,
        last_stamped: &mut Option<PreviousStamp>,
        mut emit: impl FnMut(SpanStep<'_>),
    ) {
        let first_contact = from.is_none();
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
        let min_r = self
            .radius(from.pressure, from.velocity)
            .min(self.radius(to.pressure, to.velocity));
        let spacing = if self.tip == Tip::Pencil {
            spacing.min(PENCIL_SPACING_RADIUS_FRACTION)
        } else if self.is_wet() || self.flow < 100 || self.tip == Tip::Wedge {
            if min_r >= 24. {
                spacing.min(0.28)
            } else {
                spacing.min(0.24)
            }
        } else {
            spacing
        };
        let interval = (min_r * spacing).max(0.5);
        let base_angle = if self.angle > 0 {
            f64::from(self.angle).to_radians()
        } else {
            heading.map_or(FRAC_PI_4, |h| h.atan2())
        };

        let mut stamp_at = |t: f64| {
            let pressure = (from.pressure + (to.pressure - from.pressure) * t).clamp(0., 1.);
            let tilt = (from.tilt + (to.tilt - from.tilt) * t).clamp(0., 1.);
            let velocity = (from.velocity + (to.velocity - from.velocity) * t).max(0.);
            let azimuth = if self.angle > 0 {
                base_angle
            } else if tilt > 0.08 {
                lerp_angle(from.azimuth, to.azimuth, t)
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
            let stamp = Stamp::new(self, radius, pressure, tilt, velocity, cos, sin);
            emit(SpanStep::Dab(Dab {
                center: point,
                radius,
                pressure,
                seed,
            }));
            let prev_pos =
                last_stamped.and_then(|previous| stamp.matching_previous_center(previous));
            stamp.rows(
                point,
                prev_pos,
                Neighbors::Stream,
                bounds,
                &mut |y, x, alpha| {
                    emit(SpanStep::Row { y, x, alpha });
                },
            );
            *last_stamped = stamp.previous_stamp(point);
        };

        if first_contact {
            *spacing_carry = 0.;
            stamp_at(1.);
            return;
        }
        if distance < 1e-4 {
            if (to.pressure - from.pressure).abs() > 1e-4 || (to.tilt - from.tilt).abs() > 1e-4 {
                stamp_at(1.);
            }
            return;
        }
        // Carry sub-interval micro-moves across high-frequency stylus events so
        // large brushes don't stamp 10–15x denser than their own spacing.
        // A narrower tip can make the old carry exceed the new interval.
        // Start at the current segment's origin at most once in that case.
        let carry = (*spacing_carry).min(interval);
        let total = carry + distance;
        if total < interval {
            *spacing_carry = total;
            return;
        }
        let mut traveled = interval - carry;
        while traveled <= distance + 1e-6 {
            stamp_at((traveled / distance).clamp(0., 1.));
            traveled += interval;
        }
        *spacing_carry = (distance - (traveled - interval)).max(0.);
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
                velocity_taper: 80,
                ..Brush::default()
            };
            let mut reference = vec![0u8; 128 * 128];
            let mut actual = reference.clone();
            let mut previous = None;
            let (sin, cos) = FRAC_PI_4.sin_cos();
            for (x, y, p, velocity) in [
                (-40., -51., 1., 2.2),
                (-37.5, -48., 1., 0.),
                (-23., -37., 1., 0.),
                (-23., -37., 0.4, 0.),
                (-10., -33., 0.4, 0.5),
                (13., -29., 0.4, 0.5),
                (46., 48., 1., 0.),
                (53., 54., 1., 2.),
                (53., 52.7, 1., 2.),
                (53., 56., 1., 0.),
                (48., 56., 1., 0.),
                (47.97, 55.99, 1., 0.),
                (16., 29., 1., 0.),
            ] {
                let point = Point::new(x, y);
                let stamp = Stamp::new(brush, brush.radius(p, velocity), p, 0., velocity, cos, sin);
                let add = |mask: &mut [u8], y: i32, x: i32, values: &[u8]| {
                    let start = ((y + 64) * 128 + x + 64) as usize;
                    for (dst, &src) in mask[start..].iter_mut().zip(values) {
                        *dst = (*dst).max(src);
                    }
                };
                let last = previous.and_then(|previous| stamp.matching_previous_center(previous));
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
                previous = stamp.previous_stamp(point);
            }
            assert_eq!(actual, reference, "tip {tip:?}");
        }
    }

    #[test]
    fn pressure_changes_respect_dab_spacing() {
        let count_dabs = |brush: Brush, samples: &[Sample]| {
            let mut from = None;
            let mut heading = None;
            let mut counter = 0;
            let mut carry = 0.;
            let mut previous = None;
            for &to in samples {
                brush.spans(
                    from,
                    to,
                    Neighbors::Stream,
                    Rect::ZERO,
                    &mut heading,
                    &mut counter,
                    &mut carry,
                    &mut previous,
                    |_| {},
                );
                from = Some(to);
            }
            counter
        };
        let brush = Brush {
            diameter: 100,
            sensitivity: 0,
            ..Brush::default()
        };
        let samples: Vec<_> = (0..=12)
            .map(|x| {
                Sample::at(
                    Point::new(f64::from(x), 0.),
                    if x % 2 == 0 { 0.2 } else { 0.8 },
                )
            })
            .collect();
        assert_eq!(count_dabs(brush, &samples), 1);

        // The carry from a wide tip cannot cause a cluster of stamps at the
        // beginning of a segment when the tip's radius drops abruptly.
        let brush = Brush {
            sensitivity: 100,
            ..brush
        };
        let samples = [
            Sample::at(Point::ORIGIN, 1.),
            Sample::at(Point::new(12., 0.), 1.),
            Sample::at(Point::new(12.25, 0.), 0.01),
        ];
        assert_eq!(count_dabs(brush, &samples), 2);
    }

    #[test]
    fn tilted_stamp_interpolation_crosses_the_azimuth_seam_without_spinning() {
        use std::f64::consts::PI;

        let brush = Brush {
            tip: Tip::Pencil,
            diameter: 24,
            tilt_shading: 100,
            ..Brush::default()
        };
        let from = Sample {
            azimuth: PI - 0.2,
            tilt: 0.85,
            ..Sample::at(Point::new(12., 40.), 1.)
        };
        let rows = |azimuth| {
            let to = Sample {
                azimuth,
                position: Point::new(48., 40.),
                ..from
            };
            let mut rows = Vec::new();
            brush.spans(
                Some(from),
                to,
                Neighbors::Stream,
                Rect::new(0., 0., 80., 80.),
                &mut None,
                &mut 0,
                &mut 0.,
                &mut None,
                |step| {
                    if let SpanStep::Row { y, x, alpha } = step {
                        rows.push((y, x, alpha.to_vec()));
                    }
                },
            );
            rows
        };
        let wrapped = rows(-PI + 0.2);
        let continuous = rows(PI + 0.2);
        assert_eq!(wrapped.len(), continuous.len());
        for ((y, x, alpha), (other_y, other_x, other_alpha)) in wrapped.iter().zip(&continuous) {
            assert_eq!((y, x, alpha.len()), (other_y, other_x, other_alpha.len()));
            assert!(
                alpha
                    .iter()
                    .zip(other_alpha)
                    .all(|(a, b)| a.abs_diff(*b) <= 1)
            );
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
        let upright = Stamp::new(brush, 20., 1., 0., 0., 1., 0.);
        let normal_grip = Stamp::new(brush, 20., 1., 0.35, 0., 1., 0.);
        let tilted = Stamp::new(brush, 20., 1., 0.9, 0., 1., 0.);
        // Upright and normal sketching grips (~32° tilt) stay focused; flat side-tilt stretches.
        assert_eq!(upright.coverage(30., 0., 30, 0), 0);
        assert_eq!(normal_grip.coverage(30., 0., 30, 0), 0);
        assert!(tilted.coverage(30., 0., 30, 0) > 0);
    }

    #[test]
    fn pencil_heightmap_leaves_clean_valleys_at_light_pressure_and_fills_under_firm_pressure() {
        let pencil = crate::brush::Shelf::default().active().brush;
        let light = Stamp::new(pencil, 20., 0.12, 0., 0., 1., 0.);
        let firm = Stamp::new(pencil, 20., 1.0, 0., 0., 1., 0.);
        let mut light_hits = 0usize;
        let mut light_valleys = 0usize;
        let mut firm_hits = 0usize;
        for y in -10..10 {
            for x in -10..10 {
                if light.coverage(f64::from(x), f64::from(y), x, y) > 0 {
                    light_hits += 1;
                } else {
                    light_valleys += 1;
                }
                if firm.coverage(f64::from(x), f64::from(y), x, y) > 0 {
                    firm_hits += 1;
                }
            }
        }
        // Light pressure grazes paper peaks while leaving genuine zero-alpha valleys.
        assert!(light_hits > 20 && light_valleys > 20);
        // Firm pressure pushes graphite deeper into the tooth than light pressure.
        assert!(firm_hits > light_hits);
    }

    #[test]
    fn flat_follows_stroke_direction_and_jitter_shifts_ink() {
        let flat = Brush {
            tip: Tip::Flat,
            diameter: 40,
            hardness: 100,
            ..Brush::default()
        };
        let horiz = Stamp::new(flat, 20., 1., 0., 0., 1., 0.);
        let vert = Stamp::new(flat, 20., 1., 0., 0., 0., 1.);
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
