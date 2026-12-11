// One editor tab = session = active document

use uuid::Uuid;
use xilem::kurbo::Point;

pub use crate::document::Document;

pub use super::{CanvasInteraction, Tool};

pub mod edit;
pub mod history;

pub use edit::Edit;

pub struct Session {
    pub id: Uuid,
    pub active_tool: Option<Tool>,
    pub active_canvas_interaction: CanvasInteraction,
    pub document: Document,
    pub active_layer: u8,
}

impl Session {
    pub fn new(name: String, width: u32, height: u32) -> Self {
        Self {
            id: Uuid::new_v4(),
            active_tool: Some(Tool::Brush),
            active_canvas_interaction: CanvasInteraction::Idle,
            document: Document::new(name, width, height),
            active_layer: 1,
        }
    }

    pub fn begin_brush_stroke(&mut self, point: Point) {
        if self.active_canvas_interaction == CanvasInteraction::Idle
            && self.paint_brush_sample(point)
        {
            self.active_canvas_interaction = CanvasInteraction::BrushStroke;
        }
    }

    pub fn extend_brush_stroke(&mut self, point: Point) {
        if self.active_canvas_interaction == CanvasInteraction::BrushStroke {
            self.paint_brush_sample(point);
        }
    }

    // No actual brush sample and all that yet
    pub fn paint_brush_sample(&mut self, point: Point) -> bool {
        if let Some(layer) = self.document.get_layer_mut(self.active_layer) {
            let x = point.x.floor() as u32;
            let y = point.y.floor() as u32;
            layer.update_image_buffer(x, y);

            return true;
        }

        false
    }
}
