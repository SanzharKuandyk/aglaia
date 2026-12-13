//! Resolution-independent line art. The viewport strokes the centerline directly.
//! Frame exports evaluate the same round caps and joins at pixel centers.
use std::sync::Arc;

use xilem::kurbo::{Point, Rect, Vec2};

use crate::{brush::over, config::TOOL_DIAMETER};

use super::WORLD_LIMIT;

pub const MAX_POINTS: usize = 1_048_576;
pub const MAX_PATH_POINTS: usize = 16_384;
pub const MAX_PATHS: usize = 16_384;

#[derive(Clone, Debug)]
pub struct InkPath {
    pub points: Vec<Point>,
    pub width: u32,
    pub color: [u8; 4],
    pub bounds: Rect,
}

impl InkPath {
    pub fn new(points: Vec<Point>, width: u32, color: [u8; 4]) -> Result<Self, &'static str> {
        if !TOOL_DIAMETER.contains(&width) || points.is_empty() || points.len() > MAX_PATH_POINTS {
            return Err("Invalid path size");
        }
        let mut bounds = Rect::from_points(points[0], points[0]);
        for &p in &points {
            if !p.is_finite() || p.x.abs().max(p.y.abs()) > WORLD_LIMIT as f64 {
                return Err("Path outside drawing area");
            }
            bounds = bounds.union_pt(p);
        }
        let margin = width as f64 * 0.5 + 0.5;
        Ok(Self {
            points,
            width,
            color,
            bounds: bounds.inflate(margin, margin),
        })
    }

    pub fn moved(&self, by: Vec2) -> Result<Self, &'static str> {
        Self::new(
            self.points.iter().map(|p| *p + by).collect(),
            self.width,
            self.color,
        )
    }

    fn segments(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.points.iter().copied().zip(
            self.points
                .iter()
                .copied()
                .skip(1)
                .chain(self.points.last().copied()),
        )
    }

    pub fn hit(&self, p: Point, tolerance: f64) -> bool {
        let radius = self.width as f64 * 0.5 + tolerance;
        self.bounds.inflate(tolerance, tolerance).contains(p)
            && self.segments().any(|(a, b)| distance(p, a, b) <= radius)
    }

    /// Max coverage within a path prevents dark seams between segments.
    fn accumulate(&self, x0: i32, y: i32, out: &mut [[u8; 4]], mask: &mut [u8]) {
        let y = y as f64 + 0.5;
        if y < self.bounds.y0 || y > self.bounds.y1 {
            return;
        }
        let radius = (self.width as f64 + 1.) * 0.5;
        let mut touched = out.len()..0;
        for (a, b) in self.segments() {
            if y < a.y.min(b.y) - radius || y > a.y.max(b.y) + radius {
                continue;
            }
            let left = ((a.x.min(b.x) - radius - x0 as f64).floor() as usize).min(out.len());
            let right = ((a.x.max(b.x) + radius - x0 as f64).ceil() as usize).min(out.len());
            if right <= left {
                continue;
            }
            touched.start = touched.start.min(left);
            touched.end = touched.end.max(right);
            for (i, c) in mask[left..right].iter_mut().enumerate() {
                let p = Point::new(x0 as f64 + (left + i) as f64 + 0.5, y);
                let coverage = (radius - distance(p, a, b)).clamp(0., 1.);
                *c = (*c).max((coverage * self.color[3] as f64).round() as u8);
            }
        }
        for i in touched {
            if mask[i] == 0 {
                continue;
            }
            let mut src = self.color;
            src[3] = std::mem::take(&mut mask[i]);
            out[i] = over(src, out[i]);
        }
    }
}

fn distance(p: Point, a: Point, b: Point) -> f64 {
    let delta = b - a;
    let t = ((p - a).dot(delta) / delta.hypot2().max(f64::EPSILON)).clamp(0., 1.);
    p.distance(a + delta * t)
}

pub fn vector_row(paths: &[Arc<InkPath>], x: i32, y: i32, out: &mut [[u8; 4]], mask: &mut [u8]) {
    out.fill([0; 4]);
    for path in paths {
        path.accumulate(x, y, out, mask)
    }
}
