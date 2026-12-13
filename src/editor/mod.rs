mod selection;
pub use selection::Selection;
mod session;
pub use session::{FillJob, FillResult, Session};
use xilem::kurbo::{Point, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush,
    Object,
    Hand,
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
    fn outline_points(self, start: Point, end: Point) -> Result<Vec<Point>, &'static str> {
        const MAX_SPAN: f64 = 32_768.;
        let rect = Rect::from_points(start, end);
        if rect.width().max(rect.height()) > MAX_SPAN
            || (self == Self::Line && start.distance(end) > MAX_SPAN)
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
            Self::Ellipse => {
                let center = rect.center();
                let (rx, ry) = (rect.width() / 2., rect.height() / 2.);
                // Bound chord error by a quarter pixel at the larger radius.
                let max_step = 2. * (1. - 0.25 / rx.max(ry)).acos();
                let count = ((std::f64::consts::TAU / (4. * max_step)).ceil().max(3.) as usize) * 4;
                let mut points = Vec::with_capacity(count + 1);
                for i in 0..count {
                    let theta = std::f64::consts::TAU * i as f64 / count as f64;
                    let (sin, cos) = theta.sin_cos();
                    points.push(Point::new(center.x + rx * cos, center.y + ry * sin));
                }
                points.push(points[0]);
                Ok(points)
            }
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
