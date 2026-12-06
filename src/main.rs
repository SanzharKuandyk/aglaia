use xilem::winit::error::EventLoopError;
use xilem::{EventLoop, Xilem};

// Current structure does not satisfy me, but can't figure out solid hierarchy
pub mod app;
pub mod brush;
pub mod canvas;
pub mod config;
pub mod document;
pub mod render;
pub mod session;
pub mod workspace;

use app::App;

fn main() -> Result<(), EventLoopError> {
    Xilem::new(App::new(), App::run).run_in(EventLoop::with_user_event())
}
