use std::borrow::Cow;

use xilem::kurbo::{BezPath, Point, Rect, Shape};

use crate::{
    document::{Document, LayerId},
    editor::{LassoFillMode, Selection, Session, Tool},
};

mod canvas_view;
mod gestures;
mod transform;

pub use canvas_view::CanvasView;
use gestures::Gesture;

pub struct EditorScreen {
    pub session: Session,
    pub canvas: CanvasView,
    pub(in crate::app) pending_enclose: Option<Selection>,
    pub(in crate::app) pinch_path: bool,
    gesture: Gesture,
    held: Option<Tool>,
    focused_image: Option<LayerId>,
}

impl EditorScreen {
    pub fn new(doc: Document) -> Self {
        Self {
            canvas: CanvasView::new(&doc),
            session: Session::new(doc),
            pending_enclose: None,
            pinch_path: false,
            gesture: Gesture::Idle,
            held: None,
            focused_image: None,
        }
    }

    pub fn image_focused(&self) -> bool {
        let layer = self.session.current_layer();
        self.tool() == Tool::Object
            && self.focused_image == Some(layer.id)
            && layer.visible
            && !layer.locked
            && layer.image().is_some()
    }

    pub fn focus_image(&mut self, focused: bool) {
        self.focused_image = focused
            .then_some(self.session.active())
            .filter(|_| self.session.current_layer().image().is_some());
    }

    pub fn clear_image_focus(&mut self) {
        self.focused_image = None;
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

    pub fn focus_lost(&mut self) {
        self.held = None;
        if matches!(self.gesture, Gesture::Liquify(_)) {
            self.session.end_liquify_stroke();
        }
        self.gesture = Gesture::Idle;
        self.pending_enclose = None;
        self.session.cancel();
    }

    pub fn suppress(&mut self) {
        if !self.busy() {
            self.gesture = Gesture::Suppressed;
        }
    }

    pub fn cancel(&mut self) {
        self.held = None;
        self.gesture = Gesture::Idle;
        self.focused_image = None;
        self.pending_enclose = None;
        self.session.cancel_liquify();
        self.session.cancel_finish();
        self.session.cancel_transform();
        self.session.cancel();
    }

    /// Flush any in-flight floating transform drag before committing so fast
    /// drag + Enter/Apply/tool-switch never commits a stale position or leaves
    /// a dangling float gesture.
    pub fn commit_transform(&mut self) -> Result<(), &'static str> {
        if let Gesture::Float(drag) = std::mem::take(&mut self.gesture) {
            self.session
                .apply_floating_drag(drag.preview, drag.scale_x, drag.scale_y);
            self.gesture = Gesture::Suppressed;
        }
        self.session.commit_transform()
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

    fn lasso_fill_preview(&self) -> Option<(&BezPath, Point, Point, LassoFillMode)> {
        if let Gesture::LassoFill(trace) = &self.gesture {
            Some((
                &trace.path,
                trace.origin,
                trace.farthest,
                self.session.fill_options.lasso_mode,
            ))
        } else {
            None
        }
    }

    fn outline(&self) -> Option<Cow<'_, BezPath>> {
        if let Gesture::Lasso(trace) | Gesture::Enclose(trace) = &self.gesture {
            return Some(Cow::Borrowed(&trace.path));
        }
        if !matches!(self.gesture, Gesture::Select(..))
            && let Some(path) = self.session.selection.as_ref().and_then(|s| s.polygon())
        {
            return Some(Cow::Borrowed(path));
        }
        self.marquee().map(|rect| Cow::Owned(rect.to_path(0.5)))
    }

    fn outline_preview(&self) -> Option<Vec<Point>> {
        if let Gesture::Line(tool, start, end) = self.gesture {
            self.session.outline_points(tool, start, end).ok()
        } else {
            None
        }
    }
}
