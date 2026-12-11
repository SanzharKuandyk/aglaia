pub mod session;

pub use session::Session;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush,
    Hand,
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasInteraction {
    Idle,
    Panning,
    BrushStroke,
}
