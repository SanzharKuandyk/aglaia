use xilem::view::canvas;
use xilem::{AppState, WindowId, WindowView, window};

pub use crate::engine::Canvas;

pub struct App {
    running: bool,
    main_window_id: WindowId,
    canvas: Canvas,
}

impl AppState for App {
    fn keep_running(&self) -> bool {
        self.running
    }
}

impl App {
    pub fn new() -> Self {
        Self {
            running: true,
            main_window_id: WindowId::next(),
            canvas: Canvas::default(),
        }
    }

    pub fn get_canvas(&self) -> &Canvas {
        &self.canvas
    }

    pub fn run(state: &mut App) -> impl Iterator<Item = WindowView<App>> + use<> {
        std::iter::once(
            window(
                state.main_window_id,
                "Insomnia",
                canvas(|state: &mut Self, _ctx, scene, size| {
                    state.canvas.render(scene, size);
                }),
            )
            .with_options(|o| {
                o.with_transparent(true)
                    .on_close(|state: &mut App| state.running = false)
            }),
        )
    }
}
