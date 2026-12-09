// One editor tab = session = active document

pub use crate::document::Document;

pub use super::{CanvasInteraction, Tool};

pub struct Session {
    active_tool: Option<Tool>,
    active_canvas_interaction: CanvasInteraction,
    document: Document,
}

impl Session {
    pub fn new(name: String, width: u32, height: u32) -> Self {
        Self {
            active_tool: None,
            active_canvas_interaction: CanvasInteraction::Idle,
            document: Document::new(name, width, height),
        }
    }
}
