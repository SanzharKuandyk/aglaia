use xilem::winit::error::EventLoopError;
use xilem::winit::event_loop::DeviceEvents;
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
    let event_loop = EventLoop::with_user_event().build()?;
    // Canvas input comes from window events. Masonry discards the parallel
    // raw device stream, which can otherwise wake the loop 8,000 times/s.
    event_loop.listen_device_events(DeviceEvents::Never);
    let proxy = event_loop.create_proxy();
    let (driver, windows) = Xilem::new(App::launch(), App::run)
        .into_driver_and_windows(move |event| proxy.send_event(event).map_err(|e| e.0));
    // Install the theme once. WindowView treats each new properties Arc
    // as a runtime theme swap and invalidates the whole widget tree.
    masonry_winit::app::run_with(event_loop, windows, driver, app::theme())
}
