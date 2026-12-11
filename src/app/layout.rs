use xilem::WidgetView;
use xilem::view::indexed_stack;

use super::App;
use super::screens::*;

pub fn content(app: &App) -> impl WidgetView<App> + use<> {
    let active = match app.current_screen {
        Screen::MainMenu => 0,
        Screen::EditorScreen => 1,
    };

    // Basically mounts both pages -> how much usefull it is in our case is unclear, but for
    // `seamless` switch should be right move
    indexed_stack((MainMenu::content(), EditorScreen::content())).active(active)
}
