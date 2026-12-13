//! Geometry is in logical pixels. The field, the track and their hit targets
//! share a coordinate system even at fractional display scales.
use xilem::kurbo::{Point, Rect, Size};

use super::Scale;

const FIELD_WIDTH: f64 = 48.;
const GAP: f64 = 9.;
const MIN_TRACK: f64 = 30.;
const THUMB_RADIUS: f64 = 5.;

#[derive(Clone, Copy, Default)]
pub(super) struct Geometry {
    pub field: Rect,
    pub caption: Point,
    pub track: Rect,
    compact: bool,
}

impl Geometry {
    pub fn new(size: Size, label: Size) -> Self {
        let field = Rect::new(
            (size.width - FIELD_WIDTH).max(0.),
            0.,
            size.width,
            size.height,
        );
        let center = size.height / 2.;
        // Reserve the same label column for adjacent rows of the brush editor.
        let column: f64 = if size.width >= 320. { 112. } else { 48. };
        let start = column.max(label.width + GAP);
        let end = field.x0 - GAP;
        let compact = end - start < MIN_TRACK;
        let (left, y, label_y) = if compact {
            // Compact toolbars keep the label above the rail, with the entire
            // height of the numeric field still available for text entry.
            (GAP, size.height - THUMB_RADIUS, center - THUMB_RADIUS)
        } else {
            (start, center, center)
        };
        Self {
            compact,
            field,
            caption: Point::new(0., label_y - label.height / 2.),
            track: Rect::new(left, y - 1.5, end.max(left + 1.), y + 1.5),
        }
    }

    pub fn thumb(self, fraction: f64) -> Point {
        Point::new(
            self.track.x0 + self.track.width() * fraction,
            self.track.center().y,
        )
    }

    pub fn drag(self, point: Point, scale: Scale, value: u32, fine: bool) -> Drag {
        let thumb = self.thumb(scale.fraction(value));
        let over_caption = point.x < self.track.x0 - THUMB_RADIUS
            || (self.compact && point.y < self.track.center().y - THUMB_RADIUS);
        let mode = if fine {
            Mode::Fine
        } else if over_caption {
            Mode::Scrub
        } else if !scale.automatic && point.distance(thumb) <= THUMB_RADIUS {
            // Grabbing the edge of the thumb should not jump to a new value.
            Mode::Rail {
                offset: point.x - thumb.x,
            }
        } else {
            Mode::Rail { offset: 0. }
        };
        Drag {
            origin: point.x,
            initial: value,
            mode,
        }
    }
}

enum Mode {
    Rail { offset: f64 },
    Scrub,
    Fine,
}

pub(super) struct Drag {
    origin: f64,
    initial: u32,
    mode: Mode,
}

impl Drag {
    pub fn value(&self, x: f64, track: Rect, scale: Scale) -> f64 {
        let span = f64::from(scale.max - scale.min);
        let step = f64::from(scale.step);
        let delta = x - self.origin;
        // Relative adjustments are in steps, independent of the range or
        // window width. A narrow RGB rail can still reach every channel value.
        const PIXELS_PER_STEP: f64 = 3.;
        const FINE_PIXELS_PER_STEP: f64 = 10.;
        match self.mode {
            Mode::Rail { offset } => {
                let t = ((x - offset - track.x0) / track.width()).clamp(0., 1.);
                let fraction = if scale.diameter() { t.powi(3) } else { t };
                f64::from(scale.min) + fraction * span
            }
            Mode::Scrub => f64::from(self.initial) + delta * step / PIXELS_PER_STEP,
            Mode::Fine => f64::from(self.initial) + delta * step / FINE_PIXELS_PER_STEP,
        }
    }
}
