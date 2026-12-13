use xilem::kurbo::BezPath;
use xilem::kurbo::{Point, Rect};

use crate::{
    document::Document,
    editor::{Session, Tool},
};

mod canvas_view;
mod gestures;

pub use canvas_view::CanvasView;
use gestures::Gesture;

pub struct EditorScreen {
    pub session: Session,
    pub canvas: CanvasView,
    gesture: Gesture,
    held: Option<Tool>,
}

impl EditorScreen {
    pub fn new(doc: Document) -> Self {
        Self {
            canvas: CanvasView::new(&doc),
            session: Session::new(doc),
            gesture: Gesture::Idle,
            held: None,
        }
    }

    pub fn travel(&mut self, redo: bool, steps: usize) {
        for _ in 0..steps {
            if redo {
                self.session.redo()
            } else {
                self.session.undo()
            }
        }
        let page = self.session.document.frame_rect();
        if page != self.canvas.page {
            self.session.selection = None;
            self.canvas.page = page;
            self.canvas.fit();
        }
    }

    pub fn busy(&self) -> bool {
        !matches!(self.gesture, Gesture::Idle) || self.session.drawing()
    }

    pub fn tool(&self) -> Tool {
        self.held.unwrap_or(self.session.tool)
    }

    pub fn hold(&mut self, tool: Tool) {
        if !self.busy() {
            self.held = Some(tool)
        }
    }

    pub fn release(&mut self) {
        if self.held.take().is_some() && !matches!(self.gesture, Gesture::Idle) {
            self.gesture = Gesture::Suppressed;
        }
    }

    pub fn cancel(&mut self) {
        self.held = None;
        self.gesture = Gesture::Idle;
        self.session.cancel();
    }

    fn marquee(&self) -> Option<Rect> {
        if let Gesture::Select(a, b) = self.gesture {
            let rect = Rect::from_points(a, b)
                .expand()
                .intersect(self.session.document.paint_bounds());
            (rect.area() > 0.).then_some(rect)
        } else {
            self.session.selection.as_ref().map(|s| s.bounds)
        }
    }

    fn outline(&self) -> Option<BezPath> {
        use xilem::kurbo::Shape;
        if let Gesture::Lasso(points) = &self.gesture {
            let mut path = BezPath::new();
            path.move_to(points[0]);
            for &point in &points[1..] {
                path.line_to(point)
            }
            path.close_path();
            return Some(path);
        }
        if !matches!(self.gesture, Gesture::Select(..))
            && let Some(path) = self.session.selection.as_ref().and_then(|s| s.polygon())
        {
            return Some(path.clone());
        }
        self.marquee().map(|rect| rect.to_path(0.5))
    }

    fn outline_preview(&self) -> Option<Vec<Point>> {
        if let Gesture::Line(tool, start, end) = self.gesture {
            self.session.outline_points(tool, start, end).ok()
        } else {
            None
        }
    }
}
