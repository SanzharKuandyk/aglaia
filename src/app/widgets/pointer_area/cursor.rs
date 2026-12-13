use xilem::Color;
use xilem::kurbo::{Circle, Point, Rect, Stroke};
use xilem::masonry::core::CursorIcon;
use xilem::masonry::imaging::Painter;

use crate::app::widgets::handles::Handles;

// Below this radius the outline would cover the hotspot. Keep the crosshair.
const MIN_RING_RADIUS: f64 = 2.;
const OUTLINE_WIDTH: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerCursor {
    Brush(f64),
    Eraser(f64, Color),
    Icon(CursorIcon),
    Transform(Handles),
}

impl PointerCursor {
    pub(super) fn icon(self, pressed: bool) -> CursorIcon {
        match self {
            Self::Icon(CursorIcon::Grab) if pressed => CursorIcon::Grabbing,
            Self::Icon(icon) => icon,
            Self::Transform(_) => CursorIcon::Default,
            Self::Brush(_) | Self::Eraser(..) => CursorIcon::Crosshair,
        }
    }

    pub(super) fn has_footprint(self) -> bool {
        matches!(self, Self::Brush(r) | Self::Eraser(r, _) if r >= MIN_RING_RADIUS)
    }

    pub(super) fn paint(self, painter: &mut Painter<'_>, bounds: Rect, center: Point) {
        if !self.has_footprint() {
            return;
        }
        // Both strokes straddle the exact full-pressure edge. Clip at the
        // viewport without displacing the pointer or covering its center.
        let (radius, accent, width) = match self {
            Self::Brush(radius) => (radius, Color::WHITE, 1.),
            Self::Eraser(radius, color) => (radius, color, 1.5),
            Self::Transform(_) | Self::Icon(_) => return,
        };
        let ring = Circle::new(center, radius);
        painter.push_fill_clip(bounds);
        painter
            .stroke(ring, &Stroke::new(OUTLINE_WIDTH), Color::BLACK)
            .draw();
        painter.stroke(ring, &Stroke::new(width), accent).draw();
        painter.pop_clip();
    }
}
