//! A dab's footprint, coverage rasterization and spacing are independent of the document.
use xilem::kurbo::Point;

use super::{
    Brush, Tip,
    dynamics::{
        TILT_SOFTNESS_BOOST, VELOCITY_REFERENCE_PX_MS, tilt_shading_amount, tilt_shading_axes,
    },
};

mod coverage;
mod rows;
mod spacing;
#[cfg(test)]
mod tests;

pub use coverage::{
    BRISTLES, FLAT_MAJOR_RATIO, FLAT_MINOR_RATIO, WEDGE_ALONG_RATIO, WEDGE_HARD_OFFSET,
};
pub(crate) use spacing::StampStream;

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
struct PreviousStamp {
    center: Point,
    radius: f64,
    pressure: f64,
    gain: f64,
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

// Physical heightmap contact for dry media (graphite, charcoal and pastel):
// light pressure grazes raised paper peaks (leaving deep valleys clean), while
// heavier pressure reaches deeper into the paper tooth.
const DRY_CONTACT_FLOOR: f64 = 0.20;
const MAX_TOOTH_DEPTH: f64 = 0.85;
const TOOTH_TRANSITION: f64 = 0.22;
const PENCIL_TOOTH_TRANSITION: f64 = 0.32;
const FINE_TOOTH_DIAMETER: f64 = 8.;
const COARSE_TOOTH_DIAMETER: f64 = 24.;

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
        let scale_y = if oriented { 1. } else { axes.y };
        let isotropic_circle = !oriented && roundness == 1. && tilt_amount == 0.;
        let softness = (1. - f64::from(brush.hardness) / 100. + tilt_amount * TILT_SOFTNESS_BOOST)
            .clamp(0., 1.);
        let wedge_reach = if brush.tip == Tip::Wedge {
            (0.45 + 0.78 * softness).max(1.)
        } else {
            1.
        };
        let bound_r = radius * wedge_reach + 0.5;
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
            outer_r: radius * axes.x.max(wedge_reach) + 0.5,
            outer_r2: bound_r * bound_r,
            inv_r2: (radius * radius).max(1e-9).recip(),
            roundness,
            softness,
            inv_soft_denom: (1. + radius * softness).recip(),
            inv_ex: scale_x.recip(),
            inv_ey: scale_y.recip(),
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
}
