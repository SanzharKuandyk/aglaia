use std::f64::consts::{PI, TAU};

use xilem::kurbo::Point;

/// Real-time stylus dynamics accompanying a pointer position and pressure.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stylus {
    /// Tilt from vertical: 0.0 is upright, 1.0 is flat against the tablet.
    pub tilt: f64,
    /// Orientation angle in radians (0 along +x, π/2 along +y).
    pub azimuth: f64,
    /// Stroke speed in logical pixels per millisecond.
    pub velocity: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub position: Point,
    pub pressure: f64,
    pub tilt: f64,
    pub azimuth: f64,
    pub velocity: f64,
}

impl Sample {
    pub fn at(position: Point, pressure: f64) -> Self {
        Self {
            position,
            pressure,
            tilt: 0.,
            azimuth: 0.,
            velocity: 0.,
        }
    }

    pub fn with_stylus(position: Point, pressure: f64, stylus: Stylus) -> Self {
        Self {
            position,
            pressure,
            tilt: stylus.tilt,
            azimuth: stylus.azimuth,
            velocity: stylus.velocity,
        }
    }

    /// Smooth pen jitter with bounded lag. Long moves and pen-up reach the real tip.
    pub fn stabilized(self, last: Self, strength: u8, view_scale: f64) -> Self {
        if strength == 0 {
            return self;
        }
        let amount = strength as f64 / 100.;
        // Size the lag in screen pixels, independent of document resolution.
        // Quick sweeps catch up progressively. Slow inking rejects small reversals.
        let distance = self.position.distance(last.position) * view_scale;
        let alpha = 1. - 0.94 * amount / (1. + distance / 14.);
        let response = alpha.max(0.55);
        // Smooth position heavily without blunting crisp press/lift transitions.
        let pressure_response = alpha.max(0.85);
        Self {
            position: last.position.lerp(self.position, alpha),
            pressure: last.pressure + (self.pressure - last.pressure) * pressure_response,
            tilt: last.tilt + (self.tilt - last.tilt) * response,
            azimuth: lerp_angle(last.azimuth, self.azimuth, response),
            velocity: last.velocity + (self.velocity - last.velocity) * 0.45,
        }
    }
}

pub(super) fn lerp_angle(from: f64, to: f64, t: f64) -> f64 {
    let diff = (to - from + PI).rem_euclid(TAU) - PI;
    from + diff * t
}

#[test]
fn stabilization_attenuates_wobble_in_view_coordinates() {
    let motion = |zoom: f64, level| {
        let mut last = Sample::at(Point::ORIGIN, 0.6);
        for i in 1..=30 {
            let y = if i % 2 == 0 { 1.5 } else { -1.5 };
            let raw = Sample::at(Point::new(f64::from(i) / zoom, y / zoom), 0.6);
            last = raw.stabilized(last, level, zoom);
        }
        last.position.to_vec2() * zoom
    };
    let steady = motion(1., 90);
    assert!(steady.y.abs() < 0.5);
    assert!(steady.x > 24.);
    assert!((motion(0.125, 90) - motion(4., 90)).hypot() < 1e-7);
    assert_eq!(motion(0.5, 0).y, 1.5);
}
