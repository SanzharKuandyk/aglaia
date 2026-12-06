use xilem::{AppState, WindowId, WindowView, window};

pub use crate::canvas::Canvas;

pub mod components;
pub mod screens;
pub mod widgets;

use screens::{MainMenu, Screen, WorkArea};

pub struct App {
    running: bool,
    main_window_id: WindowId,
    current_screen: Screen,

    // Screens
    main_menu: MainMenu,
    work_area: WorkArea,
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
            current_screen: Screen::MainMenu,

            main_menu: MainMenu::new(),
            work_area: WorkArea::new(),
        }
    }

    pub fn run(state: &mut App) -> impl Iterator<Item = WindowView<App>> + use<> {
        std::iter::once(
            window(
                state.main_window_id,
                "Insomnia",
                state.current_screen.content(),
            )
            .with_options(|o| {
                o.with_transparent(true)
                    .on_close(|state: &mut App| state.running = false)
            }),
        )
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
