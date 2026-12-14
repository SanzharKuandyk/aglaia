use xilem::Color;
use xilem::kurbo::{Circle, Point, Rect, Stroke};
use xilem::masonry::core::CursorIcon;
use xilem::masonry::imaging::Painter;

use crate::app::widgets::handles::Handles;

// Keep ultra-fine tips legible even when zoomed far out by clamping the drawn
// indicator ring to a visible minimum radius while showing a subtle inner dot.
const MIN_VISIBLE_RADIUS: f64 = 2.5;
const CENTER_DOT_THRESHOLD: f64 = 14.;
const OUTER_STROKE: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerCursor {
    Brush {
        radius: f64,
        preview_center: bool,
    },
    Eraser {
        radius: f64,
        accent: Color,
        preview_center: bool,
    },
    Icon(CursorIcon),
    Transform(Handles),
}

impl PointerCursor {
    pub(super) fn icon(self, pressed: bool) -> CursorIcon {
        match self {
            Self::Icon(CursorIcon::Grab) if pressed => CursorIcon::Grabbing,
            Self::Icon(icon) => icon,
            Self::Transform(_) => CursorIcon::Default,
            Self::Brush { .. } | Self::Eraser { .. } => CursorIcon::Crosshair,
        }
    }

    pub(super) fn has_footprint(self) -> bool {
        matches!(self, Self::Brush { .. } | Self::Eraser { .. })
    }

    pub(super) fn preview_at_center(self) -> bool {
        matches!(
            self,
            Self::Brush {
                preview_center: true,
                ..
            } | Self::Eraser {
                preview_center: true,
                ..
            }
        )
    }

    pub(super) fn paint(self, painter: &mut Painter<'_>, bounds: Rect, center: Point) {
        let (radius, accent, width) = match self {
            Self::Brush { radius, .. } => (radius, Color::WHITE, 1.15),
            Self::Eraser { radius, accent, .. } => (radius, accent, 1.45),
            Self::Transform(_) | Self::Icon(_) => return,
        };
        let fine = radius < MIN_VISIBLE_RADIUS;
        let drawn_radius = radius.max(MIN_VISIBLE_RADIUS);
        let ring = Circle::new(center, drawn_radius);
        let outer = Color::from_rgba8(0, 0, 0, if fine { 160 } else { 205 });
        let inner = if fine {
            accent.with_alpha(0.82)
        } else {
            accent
        };

        painter.push_fill_clip(bounds);
        painter
            .stroke(ring, &Stroke::new(outline_stroke(width)), outer)
            .draw();
        painter.stroke(ring, &Stroke::new(width), inner).draw();
        if radius >= CENTER_DOT_THRESHOLD {
            painter.fill(Circle::new(center, 2.0), outer).draw();
            painter.fill(Circle::new(center, 1.1), inner).draw();
        }
        painter.pop_clip();
    }
}

const fn outline_stroke(inner_width: f64) -> f64 {
    inner_width + OUTER_STROKE - 0.6
}
