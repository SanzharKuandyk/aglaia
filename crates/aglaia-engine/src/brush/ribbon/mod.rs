//! Continuous, direction-following ink. A stroke joins corresponding fibers
//! along smooth cubic Hermite curves instead of rotating overlapping stamps.
use xilem::kurbo::{Point, Rect, Vec2};

use super::{Brush, Sample, Tip};

mod dynamics;
mod raster;
mod tail;
#[cfg(test)]
mod tests;

use raster::{draw_link, draw_link_dual};
use tail::Tail;

#[derive(Clone, Copy)]
struct Knot {
    sample: Sample,
    axis: Vec2,
    length: f64,
    /// Damped bend metric in `0.0..=1.0` (`0` straight, `1` sharp turn) used for
    /// continuous 3D ribbon foreshortening across links without knot seams.
    turn: f64,
}

#[derive(Default)]
pub(crate) struct Ribbon {
    last: Option<Knot>,
    // Retain geometry plus previous knot position for smooth Catmull-Rom tangents
    // and pen-up taper re-evaluation across crossings.
    links: Vec<Link>,
    leg_start: usize,
}

impl Tip {
    pub(crate) fn directional(self) -> bool {
        matches!(
            self,
            Self::Flick
                | Self::Lock
                | Self::Silk
                | Self::Rake
                | Self::Shine
                | Self::OutlineLock
                | Self::ShadeRibbon
        )
    }

    pub(crate) fn dual_color(self) -> bool {
        matches!(self, Self::OutlineLock | Self::ShadeRibbon)
    }
}

// Lateral offset, relative width and strength. The asymmetry is intentional.

type Link = (Option<Point>, Knot, Knot);

impl Ribbon {
    pub fn is_tap(&self) -> bool {
        self.links.is_empty() && self.last.is_some()
    }

    pub fn disconnect(&mut self) {
        self.last = None;
        self.leg_start = self.links.len();
    }

    pub fn extend(
        &mut self,
        brush: Brush,
        to: Sample,
        bounds: Rect,
        emit: &mut impl FnMut(i32, i32, &[u8]),
    ) -> Result<(), &'static str> {
        if let Some((prev, start, end)) = self.append_link(brush, to)? {
            draw_link(brush, prev, start, end, bounds, f64::INFINITY, emit);
        }
        Ok(())
    }

    pub fn extend_dual(
        &mut self,
        brush: Brush,
        to: Sample,
        bounds: Rect,
        emit: &mut impl FnMut(i32, i32, &[(u8, u8)]),
    ) -> Result<(), &'static str> {
        if let Some((prev, start, end)) = self.append_link(brush, to)? {
            draw_link_dual(brush, prev, start, end, bounds, f64::INFINITY, emit);
        }
        Ok(())
    }

    fn append_link(&mut self, brush: Brush, to: Sample) -> Result<Option<Link>, &'static str> {
        let Some(mut start) = self.last else {
            self.last = Some(Knot {
                sample: to,
                axis: Vec2::ZERO,
                length: 0.,
                turn: 0.,
            });
            return Ok(None);
        };
        let step = to.position - start.sample.position;
        let distance = step.hypot();
        let min_step = if self.links.len() > self.leg_start
            && (to.pressure - start.sample.pressure).abs() <= 0.08
        {
            (brush.diameter as f64 * 0.08).clamp(0.5, 16.)
        } else {
            0.001
        };
        if distance < min_step {
            return Ok(None);
        }
        if self.links.len() >= 65_536 {
            return Err("Stroke too long. Use shorter strokes.");
        }
        let mut axis = Vec2::new(-step.y, step.x) / distance;
        let raw_turn = if start.axis == Vec2::ZERO {
            start.axis = axis;
            0.
        } else {
            if start.axis.dot(axis) < 0. {
                axis = -axis;
            }
            1. - start.axis.dot(axis).clamp(0., 1.)
        };
        let response = (distance / (brush.diameter as f64 * 0.28)).clamp(0.18, 1.);
        axis = (start.axis * (1. - response) + axis * response).normalize();
        let turn = (start.turn * 0.55 + raw_turn * 1.45).clamp(0., 1.);
        let prev = if self.links.len() > self.leg_start {
            self.links.last().map(|(_, a, _)| a.sample.position)
        } else {
            None
        };
        let end = Knot {
            sample: to,
            axis,
            length: start.length + distance,
            turn,
        };
        self.last = Some(end);
        let link = (prev, start, end);
        self.links.push(link);
        Ok(Some(link))
    }

    pub fn tail(&self, brush: Brush, bounds: Rect) -> Option<Tail> {
        let end = self.last?;
        if end.length < 1.
            || !matches!(
                brush.tip,
                Tip::Flick
                    | Tip::Lock
                    | Tip::Silk
                    | Tip::Shine
                    | Tip::OutlineLock
                    | Tip::ShadeRibbon
            )
        {
            return None;
        }
        let reach = fade_length(brush) + brush.diameter as f64 * 0.5 + 3.;
        let area = Rect::from_center_size(end.sample.position, (2. * reach, 2. * reach))
            .expand()
            .intersect(bounds);
        let taper_start = end.length - fade_length(brush);
        let affected = self.links[self.leg_start..]
            .iter()
            .rev()
            .take_while(|(_, _, finish)| finish.length > taper_start)
            .map(|link| tail::link_bounds(brush, link))
            .reduce(|bounds, link| bounds.union(link))?;
        Some(Tail::render(
            self,
            brush,
            area.intersect(affected).expand(),
            end.length,
        ))
    }
}

fn fade_length(brush: Brush) -> f64 {
    (brush.diameter as f64 * 2.2).clamp(14., 72.)
}
