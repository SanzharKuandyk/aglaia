use xilem::winit::error::EventLoopError;
use xilem::{EventLoop, Xilem};

pub mod app;
pub mod brush;
pub mod config;
pub mod document;
pub mod editor;
pub mod render;
pub mod workspace;

use app::App;

fn main() -> Result<(), EventLoopError> {
    Xilem::new(App::new(), App::run).run_in(EventLoop::with_user_event())
}
