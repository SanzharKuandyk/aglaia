use xilem::kurbo::{Point, Rect};

mod ellipse;
mod selection;
mod session;

pub use selection::Selection;
pub use session::{
    CurveParams, FillJob, FillMode, FillOptions, FillResult, FinishDraft, FinishMode, FinishPrefs,
    FloatingSelection, GradientParams, GradientPreset, HsvParams, LIQUIFY_DEFAULT_DIAMETER,
    LIQUIFY_DEFAULT_STRENGTH, LIQUIFY_DIAMETER_MAX, LIQUIFY_DIAMETER_MIN, LIQUIFY_STRENGTH_MAX,
    LIQUIFY_STRENGTH_MIN, LassoFillMode, LiquifyDraft, LiquifyMode, LiquifyPrefs, LiquifyScope,
    RasterJob, RecordingState, Replay, Sampling, Session, ToolPrefs, TransformMode,
    encode_tools_file, restore_tools_file,
};

// Guard against pathological work in a single input event, including at extreme zoom.
const MAX_SEGMENT_PX: f64 = 32_768.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush,
    Object,
    Hand,
    Zoom,
    Eraser,
    Picker,
    Fill,
    Line,
    Rectangle,
    Ellipse,
    Rotate,
    Select,
    Lasso,
}

impl Tool {
    fn outline_points(
        self,
        start: Point,
        end: Point,
        ellipse_error_px: f64,
    ) -> Result<Vec<Point>, &'static str> {
        let rect = Rect::from_points(start, end);
        if rect.width().max(rect.height()) > MAX_SEGMENT_PX
            || (self == Self::Line && start.distance(end) > MAX_SEGMENT_PX)
        {
            return Err("Outline too large. Zoom in and retry.");
        }
        if self == Self::Line {
            return Ok(vec![start, end]);
        }
        if rect.width().min(rect.height()) < 1. {
            return Err("Drag a wider and taller outline");
        }
        match self {
            Self::Rectangle => Ok(vec![
                rect.origin(),
                Point::new(rect.x1, rect.y0),
                Point::new(rect.x1, rect.y1),
                Point::new(rect.x0, rect.y1),
                rect.origin(),
            ]),
            Self::Ellipse => Ok(ellipse::outline(rect, ellipse_error_px)),
            _ => Err("Choose an outline tool"),
        }
    }

    fn outline_label(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            _ => unreachable!("outline tool expected"),
        }
    }
}
