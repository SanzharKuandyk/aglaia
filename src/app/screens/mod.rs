use xilem::{WidgetView, core::one_of::Either};

use super::App;

pub mod main_menu;
pub mod workarea;

pub use main_menu::MainMenu;
pub use workarea::WorkArea;

pub enum Screen {
    MainMenu,
    Workarea,
}

impl Screen {
    pub fn content(&self) -> impl WidgetView<App> + use<> {
        match self {
            Self::MainMenu => Either::A(MainMenu::content()),
            Self::Workarea => Either::B(WorkArea::content()),
        }
    }
}
