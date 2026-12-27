//! Scan a dab's bounded rows, skipping only coverage known to be unchanged.
use xilem::kurbo::{Point, Rect};

use crate::config::TOOL_DIAMETER;

use super::super::Tip;
use super::Stamp;

/// At constant pressure a circular dab only increases coverage where its
/// center is closer than the previous one. Intersect each scanline with
/// their perpendicular bisector. Keep the boundary pixel on either side
/// to avoid depending on rounding at large document coordinates.
struct Bisector {
    midpoint: Point,
    dx: f64,
    dy: f64,
}

impl Bisector {
    fn between(previous: Point, current: Point) -> Self {
        let direction = current - previous;
        Self {
            midpoint: previous.midpoint(current),
            dx: direction.x,
            dy: direction.y,
        }
    }

    fn clip(&self, y: f64, left: &mut i32, right: &mut i32) {
        let vertical = (y - self.midpoint.y) * self.dy;
        if self.dx == 0. {
            if vertical < 0. {
                *right = *left;
            }
            return;
        }
        let cross = self.midpoint.x - vertical / self.dx;
        if self.dx > 0. {
            *left = (*left).max(cross.floor() as i32);
        } else {
            *right = (*right).min(cross.ceil() as i32);
        }
    }
}

impl Stamp {
    pub(super) fn rows(
        &self,
        point: Point,
        previous: Option<Point>,
        bounds: Rect,
        emit: &mut impl FnMut(i32, i32, &[u8]),
    ) {
        let outer = self.outer_r;
        let left = ((point.x - outer).floor() as i32).max(bounds.x0 as i32);
        let right = ((point.x + outer).ceil() as i32).min(bounds.x1 as i32);
        if left >= right {
            return;
        }
        let top = ((point.y - outer).floor() as i32).max(bounds.y0 as i32);
        let bottom = ((point.y + outer).ceil() as i32).min(bounds.y1 as i32);
        // Accommodate tilt-stretched diameters up to 2.5x TOOL_DIAMETER.
        let mut row = [0; *TOOL_DIAMETER.end() as usize * 3 + 4];
        let isotropic = self.isotropic_circle && !self.brush.uses_flow() && self.brush.scatter == 0;
        let core = self.radius * f64::from(self.brush.hardness) / 100. - 0.5;
        let radial = previous.filter(|_| isotropic);
        let bisector = radial.map(|p| Bisector::between(p, point));
        let previous =
            radial.filter(|_| core >= 4. && !matches!(self.brush.tip, Tip::Air | Tip::Blender));
        for y in top..bottom {
            let dy = y as f64 + 0.5 - point.y;
            let reach = (outer * outer - dy * dy).max(0.).sqrt();
            let mut left = left.max((point.x - reach).floor() as i32);
            let mut right = right.min((point.x + reach).ceil() as i32);
            if let Some(split) = &bisector {
                split.clip(f64::from(y) + 0.5, &mut left, &mut right);
            }
            if left >= right {
                continue;
            }
            let mut draw = |start: i32, end: i32| {
                let end = end.min(start + row.len() as i32);
                if start >= end {
                    return;
                }
                let values = &mut row[..(end - start) as usize];
                for (j, value) in values.iter_mut().enumerate() {
                    let x = start + j as i32;
                    *value = self.coverage(x as f64 + 0.5 - point.x, dy, x, y);
                }
                emit(y, start, values);
            };
            if let Some(p) = previous {
                let height = y as f64 + 0.5 - p.y;
                let chord = core * core - height * height;
                if chord > 0. {
                    let reach = chord.sqrt();
                    let lo = (p.x - 0.5 - reach).ceil() as i32;
                    let hi = (p.x - 0.5 + reach).floor() as i32 + 1;
                    draw(left, lo.min(right));
                    draw(hi.max(left), right);
                    continue;
                }
            }
            draw(left, right);
        }
    }
}
