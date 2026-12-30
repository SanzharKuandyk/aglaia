use std::f64::consts::{PI, TAU};

use xilem::kurbo::Point;

// Maximum two-stage stabilizer lag in screen pixels at 100% smoothing.
// Two cascaded stages of `MAX_LAG_PX * 0.5` give C2-smooth trajectories
// independent of tablet polling rate (60–500 Hz) and canvas zoom without
// detaching the painted tip far behind the cursor.
const MAX_LAG_PX: f64 = 20.0;
const MAX_PRESSURE_LAG_PX: f64 = 12.0;
const VELOCITY_LAG_PX: f64 = 18.0;
const MAX_RELEASE_STEPS: usize = 10;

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

    /// Single-step stabilization helper for standalone callers.
    pub fn stabilized(self, last: Self, strength: u8, view_scale: f64) -> Self {
        let mut filter = StrokeFilter::seeded(last);
        filter.push(self, strength, view_scale)
    }
}

/// Exact analytical solution of `dy/ds = (r(s) - y) / lag` for a linear ramp
/// `r(s)` from `from` to `to` over arc length `ds`. Keeps curve tracking
/// polling-rate-invariant across 60 Hz mice and 240–500 Hz tablets.
fn integrate_ramp(state: Point, from: Point, to: Point, ds: f64, lag: f64) -> Point {
    if ds <= 1e-6 {
        return state;
    }
    let u = ds / lag.max(1e-6);
    let e = (-u).exp();
    let k = 1. - e;
    let ramp = if u > 1e-4 { 1. - k / u } else { 0.5 * u };
    let v = state.to_vec2() * e + from.to_vec2() * k + (to - from) * ramp;
    Point::new(v.x, v.y)
}

fn integrate_scalar_ramp(state: f64, from: f64, to: f64, ds: f64, lag: f64) -> f64 {
    if ds <= 1e-6 {
        return state;
    }
    let u = ds / lag.max(1e-6);
    let e = (-u).exp();
    let k = 1. - e;
    let ramp = if u > 1e-4 { 1. - k / u } else { 0.5 * u };
    state * e + from * k + (to - from) * ramp
}

/// Distance-normalized two-stage stroke stabilizer.
///
/// Integrating linearly across each input segment keeps the exact same curve
/// smoothness across 60 Hz mice, 240 Hz tablets, and any canvas zoom level,
/// while smoothing hand-pressure tremor without blunting crisp pen-lift tapers.
#[derive(Clone, Copy, Debug, Default)]
pub struct StrokeFilter {
    raw: Option<Sample>,
    mid_pos: Point,
    out: Option<Sample>,
}

impl StrokeFilter {
    pub fn reset(&mut self) {
        self.raw = None;
        self.out = None;
    }

    fn seeded(sample: Sample) -> Self {
        Self {
            raw: Some(sample),
            mid_pos: sample.position,
            out: Some(sample),
        }
    }

    pub fn last(&self) -> Option<Sample> {
        self.out
    }

    pub fn push(&mut self, sample: Sample, strength: u8, view_scale: f64) -> Sample {
        let Some(last) = self.out else {
            self.raw = Some(sample);
            self.mid_pos = sample.position;
            self.out = Some(sample);
            return sample;
        };
        let prev_raw = self.raw.replace(sample).unwrap_or(last);
        if strength == 0 {
            self.mid_pos = sample.position;
            self.out = Some(sample);
            return sample;
        }
        let amount = f64::from(strength.min(100)) / 100.;
        let scale = view_scale.max(1e-3);
        let ds = sample.position.distance(prev_raw.position) * scale;

        // Quadratic curve keeps 20–50% crisp and responsive while 80–100%
        // delivers deep, ribbon-smooth lineart stabilization.
        let stage_lag = (MAX_LAG_PX * 0.5 * amount * amount).max(0.5);
        let prev_mid = self.mid_pos;
        self.mid_pos = integrate_ramp(prev_mid, prev_raw.position, sample.position, ds, stage_lag);
        let position = integrate_ramp(last.position, prev_mid, self.mid_pos, ds, stage_lag);

        // Smooth pressure tremors along the stroke, but react faster when
        // lifting the pen so flick tapers stay razor-sharp.
        let dropping = sample.pressure < last.pressure;
        let base_p_lag = MAX_PRESSURE_LAG_PX * amount * amount;
        let p_lag = if dropping {
            base_p_lag * 0.4
        } else {
            base_p_lag
        };
        let pressure = if p_lag <= 0.25 {
            sample.pressure
        } else if ds > 1e-5 {
            integrate_scalar_ramp(last.pressure, prev_raw.pressure, sample.pressure, ds, p_lag)
        } else {
            let floor = if dropping {
                0.35 + 0.45 * (1. - amount)
            } else {
                0.14 + 0.56 * (1. - amount)
            };
            last.pressure + (sample.pressure - last.pressure) * floor
        }
        .clamp(0., 1.);

        let orient_k = if ds > 1e-5 {
            (1. - (-ds / stage_lag).exp()).max(0.25)
        } else {
            0.25
        };
        let tilt = last.tilt + (sample.tilt - last.tilt) * orient_k;
        let azimuth = lerp_angle(last.azimuth, sample.azimuth, orient_k);

        let velocity = if ds > 1e-5 {
            integrate_scalar_ramp(
                last.velocity,
                prev_raw.velocity,
                sample.velocity,
                ds,
                VELOCITY_LAG_PX,
            )
        } else {
            last.velocity + (sample.velocity - last.velocity) * 0.15
        }
        .max(0.);

        let filtered = Sample {
            position,
            pressure,
            tilt,
            azimuth,
            velocity,
        };
        self.out = Some(filtered);
        filtered
    }

    /// Emit tangent-continuous quadratic Bezier catch-up samples from the
    /// stabilized tip through `mid_pos` to `release`, so lifting the pen at
    /// high smoothing never leaves an undrawn gap behind the cursor.
    pub fn drain_release(&mut self, release: Sample, view_scale: f64) -> Vec<Sample> {
        let Some(last) = self.out else {
            return vec![release];
        };
        let p0 = last.position;
        let p1 = self.mid_pos;
        let p2 = release.position;
        let screen_gap = p0.distance(p2) * view_scale.max(1e-3);
        let steps = if screen_gap < 1.0 {
            1
        } else {
            ((screen_gap / 3.0).ceil() as usize).clamp(2, MAX_RELEASE_STEPS)
        };
        let mut out = Vec::with_capacity(steps);
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let inv = 1. - t;
            // Quadratic Bezier (p0, p1, p2) stays tangent to the stabilized curve.
            let pos = Point::new(
                inv * inv * p0.x + 2. * inv * t * p1.x + t * t * p2.x,
                inv * inv * p0.y + 2. * inv * t * p1.y + t * t * p2.y,
            );
            out.push(Sample {
                position: pos,
                pressure: (last.pressure + (release.pressure - last.pressure) * t).clamp(0., 1.),
                tilt: last.tilt + (release.tilt - last.tilt) * t,
                azimuth: lerp_angle(last.azimuth, release.azimuth, t),
                velocity: (last.velocity + (release.velocity - last.velocity) * t).max(0.),
            });
        }
        self.raw = Some(release);
        self.mid_pos = release.position;
        self.out = Some(release);
        out
    }
}

pub(super) fn lerp_angle(from: f64, to: f64, t: f64) -> f64 {
    let diff = (to - from + PI).rem_euclid(TAU) - PI;
    from + diff * t
}

#[test]
fn stabilization_attenuates_wobble_in_view_coordinates() {
    let motion = |zoom: f64, level| {
        let mut filter = StrokeFilter::default();
        let mut last = filter.push(Sample::at(Point::ORIGIN, 0.6), level, zoom);
        for i in 1..=40 {
            let y = if i % 2 == 0 { 1.5 } else { -1.5 };
            let raw = Sample::at(Point::new(f64::from(i) / zoom, y / zoom), 0.6);
            last = filter.push(raw, level, zoom);
        }
        last.position.to_vec2() * zoom
    };
    let steady = motion(1., 90);
    assert!(steady.y.abs() < 0.25, "expected smooth y, got {}", steady.y);
    assert!(steady.x > 10.);
    assert!((motion(0.125, 90) - motion(4., 90)).hypot() < 1e-7);
    assert_eq!(motion(0.5, 0).y, 1.5);
}

#[test]
fn high_smoothing_damps_pressure_tremor_and_is_polling_rate_independent() {
    let run = |steps: usize| {
        let mut filter = StrokeFilter::default();
        let mut last = filter.push(Sample::at(Point::ORIGIN, 0.6), 100, 1.);
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let pos = Point::new(80. * t, 24. * (t * PI).sin());
            last = filter.push(Sample::at(pos, 0.6), 100, 1.);
        }
        last.position
    };
    // 60 Hz (20 samples) vs 240 Hz (80 samples) along the same curve stay tightly aligned.
    let low_hz = run(20);
    let high_hz = run(80);
    assert!(
        low_hz.distance(high_hz) < 0.5,
        "polling rate drift too large: low={low_hz:?} high={high_hz:?} dist={}",
        low_hz.distance(high_hz)
    );

    // High smoothing damps hand pressure jitter instead of passing 85% raw tremor.
    let mut filter = StrokeFilter::default();
    filter.push(Sample::at(Point::ORIGIN, 0.6), 100, 1.);
    let mut min_p = 1.0_f64;
    let mut max_p = 0.0_f64;
    for i in 1..=30 {
        let raw_p = if i % 2 == 0 { 0.72 } else { 0.48 };
        let out = filter.push(
            Sample::at(Point::new(f64::from(i) * 2., 0.), raw_p),
            100,
            1.,
        );
        min_p = min_p.min(out.pressure);
        max_p = max_p.max(out.pressure);
    }
    assert!(
        max_p - min_p < 0.08,
        "pressure tremor should be damped at 100% smoothing: span={}",
        max_p - min_p
    );

    // Releasing the pen at 100% smoothing smoothly catches up to the cursor tip.
    let mut filter = StrokeFilter::default();
    filter.push(Sample::at(Point::ORIGIN, 0.7), 100, 1.);
    for i in 1..=20 {
        filter.push(Sample::at(Point::new(f64::from(i) * 4., 0.), 0.7), 100, 1.);
    }
    let before_release = filter.last().unwrap().position;
    assert!(before_release.x < 75. && before_release.x > 55.);
    let release = Sample::at(Point::new(80., 0.), 0.0);
    let tail = filter.drain_release(release, 1.);
    assert!(tail.len() >= 2);
    assert!(tail.last().unwrap().position.distance(release.position) < 1e-6);
    assert_eq!(tail.last().unwrap().pressure, 0.0);
}
