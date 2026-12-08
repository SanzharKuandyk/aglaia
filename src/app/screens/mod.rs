use xilem::{WidgetView, core::one_of::Either};

use super::App;

pub mod editor_screen;
pub mod main_menu;

pub use editor_screen::EditorScreen;
pub use main_menu::MainMenu;

pub enum Screen {
    MainMenu,
    EditorScreen,
}

impl Screen {
    pub fn content(&self) -> impl WidgetView<App> + use<> {
        match self {
            Self::MainMenu => Either::A(MainMenu::content()),
            Self::EditorScreen => Either::B(EditorScreen::content()),
        }
    }
}
