//! Use the same geometry for the overlay, cursor and the start of a drag.
//! The camera may mirror or rotate an image. Only its projected diagonal
//! determines which resize cursor is correct on screen.

use std::f64::consts::FRAC_PI_4;

use xilem::{
    kurbo::{Affine, Point, Vec2},
    masonry::core::CursorIcon,
};

use crate::document::PlacedImage;

const HIT_RADIUS: f64 = 9.;
const STEM: f64 = 26.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handles {
    pub corners: [Point; 4],
    pub top: Point,
    pub rotation: Point,
}

pub enum Drag {
    Move,
    Scale { pivot: Point },
    Rotate,
}

impl Drag {
    pub fn cursor(&self, center: Point, camera: Affine) -> CursorIcon {
        match self {
            Self::Rotate => CursorIcon::Grab,
            Self::Move => CursorIcon::Move,
            Self::Scale { pivot } => resize_cursor(camera * center - camera * *pivot),
        }
    }
}

fn resize_cursor(diagonal: Vec2) -> CursorIcon {
    // Opposite handles share a cursor, so four orientations cover the circle.
    let sector = (diagonal.atan2() / FRAC_PI_4).round() as i32;
    match sector.rem_euclid(4) {
        0 => CursorIcon::EwResize,
        1 => CursorIcon::NwseResize,
        2 => CursorIcon::NsResize,
        _ => CursorIcon::NeswResize,
    }
}

impl Handles {
    pub fn new(image: &PlacedImage, zoom: f64) -> Self {
        let rect = image.rect();
        let transform = image.transform();
        let corners = [
            rect.origin(),
            Point::new(rect.x1, 0.),
            Point::new(rect.x1, rect.y1),
            Point::new(0., rect.y1),
        ]
        .map(|p| transform * p);
        let top = corners[0].midpoint(corners[1]);
        let rotation = top + (top - image.placement.center).normalize() * (STEM / zoom);
        Self {
            corners,
            top,
            rotation,
        }
    }

    pub fn projected(self, camera: Affine) -> Self {
        Self {
            corners: self.corners.map(|p| camera * p),
            top: camera * self.top,
            rotation: camera * self.rotation,
        }
    }

    fn center(&self) -> Point {
        self.corners[0].midpoint(self.corners[2])
    }

    pub fn contains(&self, at: Point, zoom: f64) -> bool {
        let center = self.center();
        let inside = [1, 3].into_iter().all(|i| {
            let edge = self.corners[i] - self.corners[0];
            (at - center).dot(edge).abs() <= edge.hypot2() * 0.5
        });
        inside || center.distance(at) * zoom <= HIT_RADIUS
    }

    pub fn hit(&self, at: Point, zoom: f64) -> Option<Drag> {
        let hit = |p: Point| p.distance(at) * zoom <= HIT_RADIUS;
        if hit(self.rotation) {
            return Some(Drag::Rotate);
        }
        let center = self.center();
        if at.distance(center) * zoom > HIT_RADIUS * 0.5
            && let Some(i) = self.corners.iter().position(|&p| hit(p))
        {
            return Some(Drag::Scale {
                pivot: self.corners[(i + 2) % 4],
            });
        }
        self.contains(at, zoom).then_some(Drag::Move)
    }

    pub fn cursor(&self, at: Point) -> CursorIcon {
        self.hit(at, 1.).map_or(CursorIcon::Default, |mode| {
            mode.cursor(self.center(), Affine::IDENTITY)
        })
    }
}
