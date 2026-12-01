use xilem::winit::error::EventLoopError;
use xilem::{EventLoop, Xilem};

pub mod app;
pub mod engine;

use app::App;

fn main() -> Result<(), EventLoopError> {
    Xilem::new(App::new(), App::run).run_in(EventLoop::with_user_event())
}
