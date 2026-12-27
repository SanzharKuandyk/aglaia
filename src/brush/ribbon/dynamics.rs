//! Procedural cross-section dynamics for continuous hair and shade ribbons.
//!
//! Heavy pen pressure pulls multi-strand fibers inward into a unified lock for
//! blocking hair masses; lighter pressure lets fibers separate into crisp
//! individual wisps. Tight stroke curvature gently foreshortens the ribbon's
//! cross-section so curls twist in 3D instead of stamping as flat strips.

use super::super::Tip;

/// Cross-sectional multipliers evaluated continuously along a ribbon link.
///
/// Every hair tip is constrained so `|offset| * spread + width * swell <= 1.0`
/// and `twist <= 1.0`, guaranteeing fibers remain inside the link's bounding
/// radius for parallel tail rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StrandProfile {
    pub spread: f64,
    pub swell: f64,
    pub twist: f64,
}

impl StrandProfile {
    pub const IDENTITY: Self = Self {
        spread: 1.,
        swell: 1.,
        twist: 1.,
    };
}

// Curvature below this bend metric is treated as a straight sweep (no twist).
const TWIST_DEADZONE: f64 = 0.04;
// Maximum bend metric where the ribbon reaches full edge-on foreshortening.
const TWIST_FULL_BEND: f64 = 0.58;
// Narrowest foreshortening factor on tight hairpin turns (keeps strands legible).
const MIN_HAIR_TWIST: f64 = 0.64;
const MIN_RIBBON_TWIST: f64 = 0.68;

fn smoothstep(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Foreshortening multiplier from normalized bend `turn` (`0.0` straight, `1.0` reversal).
pub(super) fn ribbon_twist(tip: Tip, turn: f64) -> f64 {
    let min_twist = match tip {
        Tip::Lock | Tip::Silk | Tip::Rake => MIN_HAIR_TWIST,
        Tip::ShadeRibbon => MIN_RIBBON_TWIST,
        _ => return 1.,
    };
    let factor = smoothstep((turn - TWIST_DEADZONE) / (TWIST_FULL_BEND - TWIST_DEADZONE));
    lerp(1., min_twist, factor)
}

/// Evaluate pressure-driven fiber cohesion and curvature twist for hair tips.
///
/// - `pressure = 0.0` (light flick): fibers sit at full separation (`spread = 1.0`)
///   with slender widths so tips split cleanly into delicate strands.
/// - `pressure = 1.0` (firm press): fibers contract inward and swell slightly so
///   the bundle merges into one cohesive hair lock.
pub(super) fn strand_profile(tip: Tip, pressure: f64, turn: f64) -> StrandProfile {
    let cohesion = smoothstep(pressure);
    let twist = ribbon_twist(tip, turn);
    match tip {
        Tip::Lock => StrandProfile {
            spread: lerp(1.0, 0.58, cohesion),
            swell: lerp(0.72, 1.15, cohesion),
            twist,
        },
        Tip::Silk => StrandProfile {
            spread: lerp(1.0, 0.68, cohesion),
            swell: lerp(0.74, 1.18, cohesion),
            twist,
        },
        Tip::Rake => StrandProfile {
            spread: lerp(1.0, 0.72, cohesion),
            swell: lerp(0.76, 1.16, cohesion),
            twist,
        },
        _ => StrandProfile::IDENTITY,
    }
}

#[cfg(test)]
mod tests {
    use super::{StrandProfile, ribbon_twist, strand_profile};
    use crate::brush::Tip;
    use crate::brush::ribbon::raster::fibers;

    #[test]
    fn heavy_pressure_coheres_fibers_and_stays_within_unit_radius() {
        for tip in [Tip::Lock, Tip::Silk, Tip::Rake] {
            let light = strand_profile(tip, 0.05, 0.0);
            let heavy = strand_profile(tip, 0.95, 0.0);
            assert!(
                heavy.spread < light.spread,
                "{tip:?}: heavy pressure should pull strands closer"
            );
            assert!(
                heavy.swell > light.swell,
                "{tip:?}: heavy pressure should thicken strands into a unified lock"
            );
            for p_step in 0..=10 {
                let p = f64::from(p_step) / 10.;
                let prof = strand_profile(tip, p, 0.0);
                for &(offset, width, _) in fibers(tip) {
                    let reach = offset.abs() * prof.spread + width * prof.swell;
                    assert!(
                        reach <= 1.0 + 1e-6,
                        "{tip:?} p={p} exceeded unit radius bound: reach={reach}"
                    );
                }
            }
        }
    }

    #[test]
    fn sharp_turns_twist_hair_and_shade_ribbons_smoothly() {
        for tip in [Tip::Lock, Tip::Silk, Tip::Rake, Tip::ShadeRibbon] {
            let straight = ribbon_twist(tip, 0.0);
            let gentle = ribbon_twist(tip, 0.25);
            let hairpin = ribbon_twist(tip, 0.75);
            assert_eq!(straight, 1.0);
            assert!(gentle < straight && hairpin < gentle);
            assert!(hairpin >= 0.6);
        }
        assert_eq!(
            strand_profile(Tip::Flick, 0.5, 0.8),
            StrandProfile::IDENTITY
        );
        assert_eq!(ribbon_twist(Tip::OutlineLock, 0.8), 1.0);
    }
}
