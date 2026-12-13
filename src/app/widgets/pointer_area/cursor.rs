use std::sync::OnceLock;

use xilem::Color;
use xilem::kurbo::{Affine, BezPath, Circle, Point, Rect, Stroke, Vec2};
use xilem::masonry::core::CursorIcon;
use xilem::masonry::imaging::Painter;

// A tighter ring collides with the native crosshair.
const MIN_RING_RADIUS: f64 = 2.;
// Allow room for the symbol and its outline inside the canvas edge.
const ERASER_OFFSET: f64 = 17.;
const ERASER_MARGIN: f64 = 9.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerCursor {
    Brush(f64),
    Eraser(Option<f64>),
    Icon(CursorIcon),
}

impl PointerCursor {
    pub(super) fn icon(self, pressed: bool) -> CursorIcon {
        match self {
            Self::Icon(CursorIcon::Grab) if pressed => CursorIcon::Grabbing,
            Self::Icon(icon) => icon,
            Self::Brush(_) | Self::Eraser(_) => CursorIcon::Crosshair,
        }
    }

    pub(super) fn has_footprint(self) -> bool {
        matches!(self, Self::Brush(radius) if radius >= MIN_RING_RADIUS)
            || matches!(self, Self::Eraser(_))
    }

    pub(super) fn paint(self, painter: &mut Painter<'_>, bounds: Rect, center: Point) {
        let (radius, erasing) = match self {
            Self::Brush(radius) if radius >= MIN_RING_RADIUS => (Some(radius), false),
            Self::Eraser(radius) => (radius, true),
            _ => return,
        };

        painter.push_fill_clip(bounds);
        if let Some(radius) = radius.filter(|&radius| radius >= MIN_RING_RADIUS) {
            for (width, color) in [(2.75, Color::BLACK), (1., Color::WHITE)] {
                painter
                    .stroke(Circle::new(center, radius), &Stroke::new(width), color)
                    .draw();
            }
        }
        if erasing {
            let reach = ERASER_OFFSET + ERASER_MARGIN;
            let x = if center.x + reach <= bounds.x1 {
                ERASER_OFFSET
            } else {
                -ERASER_OFFSET
            };
            let y = if center.y - reach >= bounds.y0 {
                -ERASER_OFFSET
            } else {
                ERASER_OFFSET
            };
            let offset = Affine::translate(center.to_vec2() + Vec2::new(x, y));
            let glyph = eraser_glyph();
            painter.fill(glyph, Color::BLACK).transform(offset).draw();
            painter
                .stroke(glyph, &Stroke::new(1.), Color::WHITE)
                .transform(offset)
                .draw();
        }
        painter.pop_clip();
    }
}

fn eraser_glyph() -> &'static BezPath {
    static GLYPH: OnceLock<BezPath> = OnceLock::new();
    GLYPH.get_or_init(|| {
        let mut path = BezPath::new();
        path.move_to((-7., 1.));
        path.line_to((1., -7.));
        path.line_to((7., -1.));
        path.line_to((-1., 7.));
        path.close_path();
        path.move_to((-3., -3.));
        path.line_to((3., 3.));
        path
    })
}
