//! Input pressure is normalized by the OS. Calibrate only from actual pen
//! contacts, before applying either tablet response or brush sensitivity.
use std::{collections::VecDeque, mem, ops::RangeInclusive};

use super::PointerAreaAction;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(in crate::app) struct CurvePoint {
    pub x: u8,
    pub y: u8,
}

impl CurvePoint {
    pub const fn new(x: u8, y: u8) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(in crate::app) enum Response {
    Soft,
    #[default]
    Linear,
    Firm,
    Fixed,
    Custom(Curve),
}

/// Multi-point pressure transfer curve with up to 8 control points in `0..=100`
/// percentage coordinates, interpolated with a monotonic cubic Hermite spline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct Curve {
    points: [CurvePoint; Self::MAX_POINTS],
    len: u8,
}

impl Curve {
    pub const MAX_POINTS: usize = 8;
    pub const MIN_GAP: u8 = 4;
    pub const MIDPOINT: RangeInclusive<u8> = 10..=90;
    pub const FULL: RangeInclusive<u8> = 25..=100;

    pub fn linear() -> Self {
        Self::from_slice(&[
            CurvePoint::new(0, 0),
            CurvePoint::new(50, 50),
            CurvePoint::new(100, 100),
        ])
        .expect("linear curve is valid")
    }

    /// Build a curve from the legacy `tablet-2` midpoint and full-pressure parameters.
    pub fn checked(midpoint: u8, full: u8) -> Option<Self> {
        if !Self::MIDPOINT.contains(&midpoint) || !Self::FULL.contains(&full) {
            return None;
        }
        let half = full / 2;
        if full == 100 {
            Self::from_slice(&[
                CurvePoint::new(0, 0),
                CurvePoint::new(half, midpoint),
                CurvePoint::new(100, 100),
            ])
        } else {
            Self::from_slice(&[
                CurvePoint::new(0, 0),
                CurvePoint::new(half, midpoint),
                CurvePoint::new(full, 100),
                CurvePoint::new(100, 100),
            ])
        }
    }

    pub fn from_slice(src: &[CurvePoint]) -> Option<Self> {
        if src.len() < 2 || src.len() > Self::MAX_POINTS {
            return None;
        }
        if src[0].x != 0 || src[src.len() - 1].x != 100 {
            return None;
        }
        let mut points = [CurvePoint::new(0, 0); Self::MAX_POINTS];
        for (i, &pt) in src.iter().enumerate() {
            if pt.x > 100 || pt.y > 100 {
                return None;
            }
            if i > 0 && pt.x <= src[i - 1].x {
                return None;
            }
            points[i] = pt;
        }
        Some(Self {
            points,
            len: src.len() as u8,
        })
    }

    pub fn points(&self) -> &[CurvePoint] {
        &self.points[..usize::from(self.len)]
    }

    pub fn eval(self, pressure: f64) -> f64 {
        let x = pressure.clamp(0., 1.) * 100.;
        let pts = self.points();
        let n = pts.len();
        if x <= f64::from(pts[0].x) {
            return f64::from(pts[0].y) / 100.;
        }
        if x >= f64::from(pts[n - 1].x) {
            return f64::from(pts[n - 1].y) / 100.;
        }

        // Fritsch-Carlson monotonic cubic Hermite spline prevents overshoot
        // between control points while staying C1-smooth across bends.
        let mut dx = [0.; Self::MAX_POINTS];
        let mut slope = [0.; Self::MAX_POINTS];
        for i in 0..n - 1 {
            dx[i] = f64::from(pts[i + 1].x) - f64::from(pts[i].x);
            slope[i] = (f64::from(pts[i + 1].y) - f64::from(pts[i].y)) / dx[i];
        }

        let mut tangent = [0.; Self::MAX_POINTS];
        tangent[0] = slope[0];
        tangent[n - 1] = slope[n - 2];
        for i in 1..n - 1 {
            if slope[i - 1] * slope[i] <= 0. {
                tangent[i] = 0.;
            } else {
                let w1 = 2. * dx[i] + dx[i - 1];
                let w2 = dx[i] + 2. * dx[i - 1];
                tangent[i] = (w1 + w2) / (w1 / slope[i - 1] + w2 / slope[i]);
            }
        }
        for i in 0..n - 1 {
            if slope[i].abs() < 1e-9 {
                tangent[i] = 0.;
                tangent[i + 1] = 0.;
            } else {
                let a = tangent[i] / slope[i];
                let b = tangent[i + 1] / slope[i];
                let norm = a * a + b * b;
                if norm > 9. {
                    let scale = 3. / norm.sqrt();
                    tangent[i] = scale * a * slope[i];
                    tangent[i + 1] = scale * b * slope[i];
                }
            }
        }

        let seg = (0..n - 1)
            .find(|&i| x <= f64::from(pts[i + 1].x))
            .unwrap_or(n - 2);
        let h = dx[seg];
        let t = ((x - f64::from(pts[seg].x)) / h).clamp(0., 1.);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2. * t3 - 3. * t2 + 1.;
        let h10 = t3 - 2. * t2 + t;
        let h01 = -2. * t3 + 3. * t2;
        let h11 = t3 - t2;
        let y = h00 * f64::from(pts[seg].y)
            + h10 * h * tangent[seg]
            + h01 * f64::from(pts[seg + 1].y)
            + h11 * h * tangent[seg + 1];
        (y / 100.).clamp(0., 1.)
    }

    pub fn move_point(&mut self, index: usize, x: u8, y: u8) {
        let n = usize::from(self.len);
        if index >= n {
            return;
        }
        let y = y.min(100);
        if index == 0 {
            self.points[0] = CurvePoint::new(0, y);
        } else if index + 1 == n {
            self.points[index] = CurvePoint::new(100, y);
        } else {
            let lo = self.points[index - 1].x.saturating_add(Self::MIN_GAP);
            let hi = self.points[index + 1].x.saturating_sub(Self::MIN_GAP);
            let clamped_x = if lo <= hi {
                x.clamp(lo, hi)
            } else {
                self.points[index].x
            };
            self.points[index] = CurvePoint::new(clamped_x, y);
        }
    }

    pub fn add_point(&mut self, x: u8, y: u8) -> Option<usize> {
        let n = usize::from(self.len);
        if n >= Self::MAX_POINTS {
            return None;
        }
        let x = x.clamp(Self::MIN_GAP, 100 - Self::MIN_GAP);
        let y = y.min(100);
        let pos = self.points()[..n].partition_point(|p| p.x < x);
        if pos == 0 || pos >= n {
            return None;
        }
        if x < self.points[pos - 1].x.saturating_add(Self::MIN_GAP)
            || x > self.points[pos].x.saturating_sub(Self::MIN_GAP)
        {
            return None;
        }
        for i in (pos..n).rev() {
            self.points[i + 1] = self.points[i];
        }
        self.points[pos] = CurvePoint::new(x, y);
        self.len += 1;
        Some(pos)
    }

    pub fn remove_point(&mut self, index: usize) -> bool {
        let n = usize::from(self.len);
        if index == 0 || index + 1 >= n || n <= 2 {
            return false;
        }
        for i in index..n - 1 {
            self.points[i] = self.points[i + 1];
        }
        self.points[n - 1] = CurvePoint::new(0, 0);
        self.len -= 1;
        true
    }

    pub fn encode(&self) -> String {
        self.points()
            .iter()
            .map(|p| format!("{},{}", p.x, p.y))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub fn decode(spec: &str) -> Option<Self> {
        let mut pts = Vec::with_capacity(Self::MAX_POINTS);
        for pair in spec.split(';') {
            let (x, y) = pair.split_once(',')?;
            pts.push(CurvePoint::new(x.parse().ok()?, y.parse().ok()?));
        }
        Self::from_slice(&pts)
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
            Self::Custom(curve) => curve.eval(p),
        }
    }

    /// Convert any response preset into an editable multi-point curve.
    pub fn to_curve(self) -> Curve {
        match self {
            Self::Custom(curve) => curve,
            Self::Linear => Curve::linear(),
            Self::Soft => Curve::from_slice(&[
                CurvePoint::new(0, 0),
                CurvePoint::new(25, 50),
                CurvePoint::new(50, 71),
                CurvePoint::new(100, 100),
            ])
            .expect("soft curve is valid"),
            Self::Firm => Curve::from_slice(&[
                CurvePoint::new(0, 0),
                CurvePoint::new(50, 25),
                CurvePoint::new(75, 56),
                CurvePoint::new(100, 100),
            ])
            .expect("firm curve is valid"),
            Self::Fixed => Curve::from_slice(&[CurvePoint::new(0, 100), CurvePoint::new(100, 100)])
                .expect("fixed curve is valid"),
        }
    }

    pub fn encode(self) -> String {
        match self {
            Self::Soft => "Soft".into(),
            Self::Linear => "Linear".into(),
            Self::Firm => "Firm".into(),
            Self::Fixed => "Fixed".into(),
            Self::Custom(c) => format!("Points {}", c.encode()),
        }
    }

    pub fn decode_from<'a>(
        fields: &mut impl Iterator<Item = &'a str>,
        custom: bool,
    ) -> Option<Self> {
        match fields.next()? {
            "Soft" => Some(Self::Soft),
            "Linear" => Some(Self::Linear),
            "Firm" => Some(Self::Firm),
            "Fixed" if custom => Some(Self::Fixed),
            "Custom" if custom => Some(Self::Custom(Curve::checked(
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
            )?)),
            "Points" if custom => Some(Self::Custom(Curve::decode(fields.next()?)?)),
            _ => None,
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
        // Ignore one unusually heavy or light stroke. Place a movable knot at the
        // artist's median working pressure (mapped to 50%) and ceiling at median peak.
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
        let full = peaks[Self::STROKES / 2].clamp(*Curve::FULL.start(), *Curve::FULL.end());
        let typical =
            centers[Self::STROKES / 2].clamp(Curve::MIN_GAP, full.saturating_sub(Curve::MIN_GAP));
        if full == 100 {
            Curve::from_slice(&[
                CurvePoint::new(0, 0),
                CurvePoint::new(typical, 50),
                CurvePoint::new(100, 100),
            ])
        } else {
            Curve::from_slice(&[
                CurvePoint::new(0, 0),
                CurvePoint::new(typical, 50),
                CurvePoint::new(full, 100),
                CurvePoint::new(100, 100),
            ])
        }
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

    #[test]
    fn multi_point_curve_adds_moves_removes_and_interpolates_monotonically() {
        let mut curve = Curve::linear();
        let idx = curve.add_point(25, 40).unwrap();
        assert_eq!(curve.points().len(), 4);
        assert!((curve.eval(0.25) - 0.40).abs() < 1e-6);

        curve.move_point(idx, 20, 45);
        assert!((curve.eval(0.20) - 0.45).abs() < 1e-6);

        let mut prev = 0.;
        for step in 0..=100 {
            let y = curve.eval(f64::from(step) / 100.);
            assert!(y + 1e-9 >= prev, "curve dipped at {step}%: {y} < {prev}");
            prev = y;
        }

        assert!(curve.remove_point(idx));
        assert!(!curve.remove_point(0));
        assert_eq!(curve.points().len(), 3);
        assert_eq!(Curve::decode(&curve.encode()), Some(curve));
    }
}
