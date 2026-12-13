//! Input pressure is normalized by the OS. Calibrate only from actual pen
//! contacts, before applying either tablet response or brush sensitivity.
use std::{collections::VecDeque, mem, ops::RangeInclusive};

use super::PointerAreaAction;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(in crate::app) enum Response {
    Soft,
    #[default]
    Linear,
    Firm,
    Fixed,
    Custom(Curve),
}

/// Piecewise linear through (0, 0), (full / 2, midpoint) and (full, 1).
/// Integers are percentages so settings round-trip exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct Curve {
    pub midpoint: u8,
    pub full: u8,
}

impl Curve {
    pub const MIDPOINT: RangeInclusive<u8> = 10..=90;
    pub const FULL: RangeInclusive<u8> = 25..=100;

    pub fn checked(midpoint: u8, full: u8) -> Option<Self> {
        (Self::MIDPOINT.contains(&midpoint) && Self::FULL.contains(&full))
            .then_some(Self { midpoint, full })
    }
}

impl Response {
    pub fn map(self, pressure: f64) -> f64 {
        let p = pressure.clamp(0., 1.);
        match self {
            Self::Soft => p.sqrt(),
            Self::Linear => p,
            Self::Firm => p * p,
            Self::Fixed => 1.,
            Self::Custom(curve) => {
                let input = (p * 100. / f64::from(curve.full)).min(1.);
                let mid = f64::from(curve.midpoint) / 100.;
                if input <= 0.5 {
                    input * 2. * mid
                } else {
                    mid + (input * 2. - 1.) * (1. - mid)
                }
            }
        }
    }

    pub fn controls(self) -> Curve {
        if let Self::Custom(curve) = self {
            return curve;
        }
        let midpoint = if self == Self::Fixed {
            50
        } else {
            (self.map(0.5) * 100.).round() as u8
        };
        Curve {
            midpoint,
            full: 100,
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct Calibration {
    finished: VecDeque<Vec<u8>>,
    current: Vec<u8>,
    samples: usize,
}

impl Calibration {
    pub const STROKES: usize = 3;
    // Coarsen long traces in place. Keep the graph bounded on high-rate tablets.
    const MAX_POINTS: usize = 256;
    const MIN_SAMPLES: usize = 4;
    const MIN_RANGE: u8 = 12;

    pub fn cancel(&mut self) {
        self.current.clear();
        self.samples = 0;
    }

    pub fn record(&mut self, event: PointerAreaAction) {
        use PointerAreaAction::*;
        let pressure = match event {
            Pressed { pressure, .. } => {
                self.cancel();
                pressure
            }
            Moved { pressure, .. } if !self.current.is_empty() => pressure,
            Released { .. } => {
                if self.current.len() >= Self::MIN_SAMPLES {
                    if self.finished.len() == Self::STROKES {
                        self.finished.pop_front();
                    }
                    self.finished.push_back(mem::take(&mut self.current));
                }
                self.cancel();
                return;
            }
            Cancelled => return self.cancel(),
            _ => return,
        };
        if !pressure.is_finite() {
            return self.cancel();
        }
        // Keep equal time buckets at a constant reporting rate. After each
        // compaction the next buckets must span twice as many samples too.
        let stride = self.samples.div_ceil(Self::MAX_POINTS).next_power_of_two();
        let new_bucket = self.samples.is_multiple_of(stride);
        self.samples += 1;
        let value = (pressure.clamp(0., 1.) * 100.).round() as u8;
        if !new_bucket && let Some(peak) = self.current.last_mut() {
            *peak = (*peak).max(value);
            return;
        }
        if self.current.len() == Self::MAX_POINTS {
            for i in 0..Self::MAX_POINTS / 2 {
                self.current[i] = self.current[i * 2].max(self.current[i * 2 + 1]);
            }
            self.current.truncate(Self::MAX_POINTS / 2);
        }
        self.current.push(value);
    }

    pub fn traces(&self) -> impl Iterator<Item = &[u8]> {
        self.finished
            .iter()
            .map(Vec::as_slice)
            .chain((!self.current.is_empty()).then_some(self.current.as_slice()))
    }

    pub fn count(&self) -> usize {
        self.finished.len()
    }

    pub fn suggestion(&self) -> Option<Curve> {
        if self.count() != Self::STROKES {
            return None;
        }
        // Ignore one unusually heavy or light stroke. Use the median peak
        // for full pressure and map the typical working pressure toward 50%.
        let mut peaks = [0; Self::STROKES];
        let mut centers = [0; Self::STROKES];
        for (i, trace) in self.finished.iter().enumerate() {
            let mut sorted = trace.clone();
            sorted.sort_unstable();
            let peak = *sorted.last()?;
            if peak - sorted[0] < Self::MIN_RANGE {
                return None;
            }
            peaks[i] = peak;
            centers[i] = sorted[sorted.len() / 2];
        }
        peaks.sort_unstable();
        centers.sort_unstable();
        let full = peaks[Self::STROKES / 2];
        let typical = f64::from(centers[Self::STROKES / 2]) / f64::from(full);
        // Solve map(typical) = 1/2 on the relevant half of the curve.
        // At either endpoint use the strongest allowed correction.
        let midpoint = if typical <= 0. {
            1.
        } else if typical >= 1. {
            0.
        } else if typical <= 0.5 {
            0.5 / (2. * typical)
        } else {
            1. - 0.5 / (2. * (1. - typical))
        };
        let midpoint = (midpoint * 100.).round() as u8;
        Curve::checked(
            midpoint.clamp(*Curve::MIDPOINT.start(), *Curve::MIDPOINT.end()),
            full,
        )
    }
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::Point;

    use super::*;

    fn stroke(c: &mut Calibration, pressures: &[f64]) {
        use PointerAreaAction::*;
        let point = Point::ORIGIN;
        c.record(Pressed {
            point,
            pressure: pressures[0],
        });
        for &pressure in &pressures[1..] {
            c.record(Moved { point, pressure });
        }
        c.record(Released {
            point,
            pressure: 0.,
        });
    }

    #[test]
    fn long_pen_ramp_preserves_time_scale_and_peak() {
        let mut c = Calibration::default();
        let ramp = (1..=4096).map(|n| f64::from(n) / 4096.).collect::<Vec<_>>();
        stroke(&mut c, &ramp);
        let trace = c.traces().next().unwrap();
        assert_eq!(trace.len(), Calibration::MAX_POINTS);
        assert_eq!(trace[trace.len() / 2 - 1], 50);
        assert_eq!(trace.last(), Some(&100));
    }

    #[test]
    fn calibrate_from_three_variable_strokes_and_reject_flat_input() {
        let mut c = Calibration::default();
        for _ in 0..3 {
            stroke(&mut c, &[1.; 400]);
        }
        assert!(c.suggestion().is_none());
        for peak in [0.8, 0.95, 0.8] {
            stroke(&mut c, &[0.05, 0.2, 0.25, peak, 0.35]);
        }
        let response = Response::Custom(c.suggestion().unwrap());
        assert_eq!(response.map(0.), 0.);
        assert!((response.map(0.25) - 0.5).abs() < 0.01);
        assert_eq!(response.map(0.8), 1.);
        assert_eq!(c.count(), 3);
        assert!(c.traces().all(|t| t.len() <= Calibration::MAX_POINTS));
    }
}
