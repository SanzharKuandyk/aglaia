//! Use the same geometry for the overlay, cursor and the start of a drag.
//! The camera may mirror or rotate an image. Only its projected direction
//! determines which resize cursor is correct on screen.

use std::f64::consts::FRAC_PI_4;

use xilem::{
    kurbo::{Affine, Point, Rect, Vec2},
    masonry::core::CursorIcon,
};

use crate::document::PlacedImage;

const HIT_RADIUS: f64 = 12.;
const EDGE_HIT_DISTANCE: f64 = 8.;
pub(crate) const MIN_SIDE_HANDLE_PX: f64 = 44.;
const STEM: f64 = 26.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handles {
    pub corners: [Point; 4],
    /// Edge midpoints: `[Top, Right, Bottom, Left]`.
    pub sides: [Point; 4],
    pub top: Point,
    pub rotation: Point,
    pub with_sides: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    Move,
    Scale { pivot: Point },
    Stretch { pivot: Point, horizontal: bool },
    Rotate,
}

impl Drag {
    pub fn cursor(&self, center: Point, camera: Affine) -> CursorIcon {
        match self {
            Self::Rotate => CursorIcon::Grab,
            Self::Move => CursorIcon::Move,
            Self::Scale { pivot } | Self::Stretch { pivot, .. } => {
                resize_cursor(camera * center - camera * *pivot)
            }
        }
    }
}

fn resize_cursor(direction: Vec2) -> CursorIcon {
    // Opposite handles share a cursor, so four orientations cover the circle.
    let sector = (direction.atan2() / FRAC_PI_4).round() as i32;
    match sector.rem_euclid(4) {
        0 => CursorIcon::EwResize,
        1 => CursorIcon::NwseResize,
        2 => CursorIcon::NsResize,
        _ => CursorIcon::NeswResize,
    }
}

fn distance_to_segment(point: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let len2 = ab.hypot2();
    if len2 < 1e-9 {
        return point.distance(a);
    }
    let t = ((point - a).dot(ab) / len2).clamp(0., 1.);
    point.distance(a + ab * t)
}

impl Handles {
    pub fn new(image: &PlacedImage, zoom: f64) -> Self {
        Self::build(
            image.rect(),
            image.placement.center,
            image.transform(),
            zoom,
            false,
        )
    }

    pub fn with_edges(rect: Rect, center: Point, transform: Affine, zoom: f64) -> Self {
        Self::build(rect, center, transform, zoom, true)
    }

    fn build(rect: Rect, center: Point, transform: Affine, zoom: f64, with_sides: bool) -> Self {
        let corners = [
            rect.origin(),
            Point::new(rect.x1, rect.y0),
            Point::new(rect.x1, rect.y1),
            Point::new(rect.x0, rect.y1),
        ]
        .map(|p| transform * p);
        let sides = [
            corners[0].midpoint(corners[1]),
            corners[1].midpoint(corners[2]),
            corners[2].midpoint(corners[3]),
            corners[3].midpoint(corners[0]),
        ];
        let top = sides[0];
        let up = top - center;
        let dir = if up.hypot2() > 1e-9 {
            up.normalize()
        } else {
            Vec2::new(0., -1.)
        };
        let rotation = top + dir * (STEM / zoom);
        Self {
            corners,
            sides,
            top,
            rotation,
            with_sides,
        }
    }

    pub fn projected(self, camera: Affine) -> Self {
        Self {
            corners: self.corners.map(|p| camera * p),
            sides: self.sides.map(|p| camera * p),
            top: camera * self.top,
            rotation: camera * self.rotation,
            with_sides: self.with_sides,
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
        if self.rotation.distance(at) * zoom <= HIT_RADIUS {
            return Some(Drag::Rotate);
        }
        let min_side = self.corners[1]
            .distance(self.corners[0])
            .min(self.corners[3].distance(self.corners[0]))
            * zoom;
        let corner_r = (min_side * 0.28).clamp(5.5, HIT_RADIUS);
        let edge_r = (min_side * 0.18).clamp(4.5, EDGE_HIT_DISTANCE);
        let move_core = (min_side * 0.30).clamp(6., HIT_RADIUS * 0.6);
        let center = self.center();
        if at.distance(center) * zoom > move_core {
            if let Some(i) = self
                .corners
                .iter()
                .position(|&p| p.distance(at) * zoom <= corner_r)
            {
                return Some(Drag::Scale {
                    pivot: self.corners[(i + 2) % 4],
                });
            }
            if self.with_sides {
                for i in 0..4 {
                    let a = self.corners[i];
                    let b = self.corners[(i + 1) % 4];
                    if a.distance(b) * zoom < MIN_SIDE_HANDLE_PX {
                        continue;
                    }
                    if self.sides[i].distance(at) * zoom <= corner_r
                        || distance_to_segment(at, a, b) * zoom <= edge_r
                    {
                        return Some(Drag::Stretch {
                            pivot: self.sides[(i + 2) % 4],
                            horizontal: i == 1 || i == 3,
                        });
                    }
                }
            }
        }
        self.contains(at, zoom).then_some(Drag::Move)
    }

    pub fn cursor(&self, at: Point) -> CursorIcon {
        self.hit(at, 1.).map_or(CursorIcon::Default, |mode| {
            mode.cursor(self.center(), Affine::IDENTITY)
        })
    }
}
