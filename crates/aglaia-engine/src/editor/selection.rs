//! Selection coverage at pixel centers. Masks store crossing positions per row.
use std::sync::Arc;

use xilem::kurbo::{BezPath, Point, Rect, Shape};

#[derive(Clone, Debug)]
pub struct Selection {
    pub bounds: Rect,
    polygon: Option<Arc<Mask>>,
}

impl PartialEq for Selection {
    fn eq(&self, other: &Self) -> bool {
        self.bounds == other.bounds
            && match (&self.polygon, &other.polygon) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }
    }
}

#[derive(Debug)]
struct Mask {
    outline: BezPath,
    rows: Vec<Vec<i32>>,
}

impl From<Rect> for Selection {
    fn from(bounds: Rect) -> Self {
        Self {
            bounds,
            polygon: None,
        }
    }
}

impl Selection {
    pub(super) fn from_pixel_runs(bounds: Rect, rows: Vec<Vec<i32>>) -> Self {
        Self {
            bounds,
            polygon: Some(Arc::new(Mask {
                outline: bounds.to_path(0.5),
                rows,
            })),
        }
    }

    pub fn lasso(points: &[Point], clip: Rect) -> Result<Self, &'static str> {
        if points.len() < 3 {
            return Err("Outline a larger region");
        }
        let mut outline = BezPath::new();
        outline.move_to(points[0]);
        for &p in &points[1..] {
            outline.line_to(p)
        }
        outline.close_path();
        let bounds = outline.bounding_box().expand().intersect(clip);
        if bounds.area() == 0. || bounds.height() > 8192. || bounds.width() > 8192. {
            return Err("Select a region up to 8192 × 8192");
        }
        let mut rows = vec![Vec::new(); bounds.height() as usize];
        let mut remaining = 1_048_576usize;
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
            if a.y == b.y {
                continue;
            }
            let y0 = ((a.y - 0.5).ceil() as i32).max(bounds.y0 as i32);
            let y1 = ((b.y - 0.5).ceil() as i32).min(bounds.y1 as i32);
            for y in y0..y1 {
                remaining = remaining.checked_sub(1).ok_or("Lasso is too complex")?;
                let x = a.x + (b.x - a.x) * (y as f64 + 0.5 - a.y) / (b.y - a.y);
                rows[(y - bounds.y0 as i32) as usize].push((x - 0.5).ceil() as i32);
            }
        }
        for row in &mut rows {
            row.sort_unstable()
        }
        Ok(Self {
            bounds,
            polygon: Some(Arc::new(Mask { outline, rows })),
        })
    }

    pub fn polygon(&self) -> Option<&BezPath> {
        self.polygon.as_ref().map(|p| &p.outline)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        if !self.bounds.contains(Point::new(x as f64, y as f64)) {
            return false;
        }
        self.polygon.as_ref().is_none_or(|mask| {
            let row = &mask.rows[(y - self.bounds.y0 as i32) as usize];
            row.partition_point(|&v| v <= x) % 2 == 1
        })
    }
}
