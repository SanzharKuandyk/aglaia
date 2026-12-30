//! Pressure and velocity curves shared by raster tips, ribbons and the cursor.
use xilem::kurbo::Vec2;

use crate::config::TOOL_DIAMETER;

use super::{Brush, Tip};

// Pressure response curves: exponents > 1.0 keep light touches fine and
// controllable so strokes ramp up cleanly like traditional nibs and pencils
// instead of swelling to full thickness at mid-pressure.
const OPACITY_PRESSURE_GAMMA: f64 = 1.55;
const SIZE_PRESSURE_GAMMA: f64 = 1.60;
const NIB_PRESSURE_GAMMA: f64 = 1.95;
const MIN_RADIUS_PX: f64 = 0.35;

// Stylus tilt (0 = vertical, 1 = flat) stays a focused upright point through a
// normal sketching grip (~42° from vertical), then opens smoothly into side shading.
const TILT_SHADING_START: f64 = 0.46;
const TILT_STRETCH_MAX: f64 = 1.65;
const TILT_SQUEEZE_MAX: f64 = 0.30;
const TILT_SQUEEZE_FLOOR: f64 = 0.45;
pub(super) const TILT_SOFTNESS_BOOST: f64 = 0.25;
const VELOCITY_TAPER_FLOOR_PX_MS: f64 = 0.35;
const VELOCITY_REFERENCE_PX_MS: f64 = 2.2;
const VELOCITY_TAPER_MAX: f64 = 0.68;

pub(super) fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Normalized velocity taper in `[0.0, 1.0]` shared by size tapering and grain dry-out.
/// Keeps slow careful strokes below `VELOCITY_TAPER_FLOOR_PX_MS` completely unaffected.
pub(super) fn velocity_taper_amount(velocity: f64, strength: u8) -> f64 {
    if strength == 0 || velocity <= VELOCITY_TAPER_FLOOR_PX_MS {
        return 0.;
    }
    let speed = ((velocity - VELOCITY_TAPER_FLOOR_PX_MS)
        / (VELOCITY_REFERENCE_PX_MS - VELOCITY_TAPER_FLOOR_PX_MS))
        .clamp(0., 1.);
    smoothstep(speed) * f64::from(strength) / 100.
}

pub fn tilt_shading_amount(tilt: f64, strength: f64) -> f64 {
    let engaged = (tilt - TILT_SHADING_START) / (1. - TILT_SHADING_START);
    smoothstep(engaged) * strength.clamp(0., 1.)
}

/// Scale along and across the stylus azimuth, shared by stamps and cursors.
pub fn tilt_shading_axes(amount: f64) -> Vec2 {
    Vec2::new(
        1. + TILT_STRETCH_MAX * amount,
        (1. - TILT_SQUEEZE_MAX * amount).max(TILT_SQUEEZE_FLOOR),
    )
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
        let speed_factor =
            1. - VELOCITY_TAPER_MAX * velocity_taper_amount(velocity, self.velocity_taper);
        (self.diameter.min(*TOOL_DIAMETER.end()) as f64
            * 0.5
            * (1. - self.sensitivity as f64 / 100. * (1. - curve))
            * speed_factor)
            .max(MIN_RADIUS_PX)
    }
}
