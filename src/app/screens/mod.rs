pub mod editor_screen;
pub mod main_menu;

pub use editor_screen::EditorScreen;
pub use main_menu::MainMenu;

pub enum Screen {
    MainMenu,
    EditorScreen,
}
