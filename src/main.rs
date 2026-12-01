use xilem::winit::error::EventLoopError;
use xilem::{EventLoop, WindowOptions, Xilem};

pub mod app;
pub mod engine;

use app::App;

fn main() -> Result<(), EventLoopError> {
    Xilem::new_simple(App::default(), App::view, WindowOptions::new("Canvas"))
        .run_in(EventLoop::with_user_event())
}
