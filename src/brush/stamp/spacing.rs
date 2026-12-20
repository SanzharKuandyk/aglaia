//! Resample ordered input by distance so dab spacing does not depend on event rate.
use std::f64::consts::{FRAC_PI_4, TAU};

use xilem::kurbo::{Rect, Vec2};

use super::super::{Brush, Quality, Sample, Tip, ink::dab_hash, lerp_angle};
use super::{Dab, PreviousStamp, SpanStep, Stamp};

const PENCIL_SPACING_RADIUS_FRACTION: f64 = 0.20;
const SCATTER_RADIUS_RATIO: f64 = 0.75;

/// Distance carry and geometry shared by consecutive dabs in a stroke.
#[derive(Default)]
pub(crate) struct StampStream {
    heading: Option<Vec2>,
    dab_counter: u32,
    spacing_carry: f64,
    last_stamped: Option<PreviousStamp>,
}

impl StampStream {
    pub(crate) fn disconnect(&mut self) {
        self.heading = None;
        self.spacing_carry = 0.;
        self.last_stamped = None;
    }

    #[cfg(test)]
    pub(crate) fn dab_count(&self) -> u32 {
        self.dab_counter
    }
}

impl Brush {
    pub(crate) fn spans(
        self,
        from: Option<Sample>,
        to: Sample,
        bounds: Rect,
        stream: &mut StampStream,
        mut emit: impl FnMut(SpanStep<'_>),
    ) {
        let StampStream {
            heading,
            dab_counter,
            spacing_carry,
            last_stamped,
        } = stream;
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
                let jitter_angle = dab_hash(seed.wrapping_mul(3) ^ 0xA5A5_1234) * TAU;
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
            stamp.rows(point, prev_pos, bounds, &mut |y, x, alpha| {
                emit(SpanStep::Row { y, x, alpha });
            });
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
