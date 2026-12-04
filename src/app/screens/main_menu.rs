use xilem::WidgetView;
use xilem::view::{flex_col, text_button};

use crate::App;

use super::Screen;

pub struct MainMenu {}

impl MainMenu {
    pub fn new() -> Self {
        Self {}
    }

    pub fn content() -> impl WidgetView<App> + use<> {
        flex_col((text_button("Draw", |app: &mut App| {
            app.work_area.create_document(600, 900);
            app.current_screen = Screen::Workarea;
        }),))
    }
}
