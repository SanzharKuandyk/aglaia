pub mod session;

pub use session::Session;

pub enum Tool {
    Brush,
    Hand,
    Eraser,
}

pub enum CanvasInteraction {
    Idle,
    Panning {},
    BrushStroke {},
}
