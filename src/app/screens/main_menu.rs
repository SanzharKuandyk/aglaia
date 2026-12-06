use std::num::NonZeroU32;

use xilem::WidgetView;
use xilem::core::lens;
use xilem::view::{flex_col, text_button};

use crate::App;
use crate::app::components::NewDocumentForm;

use super::Screen;

pub struct MainMenu {
    pub new_document_form: NewDocumentForm,
}

impl MainMenu {
    pub fn new() -> Self {
        Self {
            new_document_form: NewDocumentForm::new(),
        }
    }

    pub fn content() -> impl WidgetView<App> + use<> {
        let form = lens(NewDocumentForm::content, |app: &mut App| {
            &mut app.main_menu.new_document_form
        });

        let draw = text_button("Draw", |app: &mut App| {
            let draft = &app.main_menu.new_document_form;
            let (Ok(width), Ok(height)) = (
                draft.width.trim().parse::<NonZeroU32>(),
                draft.height.trim().parse::<NonZeroU32>(),
            ) else {
                return;
            };

            app.work_area
                .create_session(draft.name.clone(), width.get(), height.get());
            app.current_screen = Screen::Workarea;
        });

        flex_col((form, draw))
    }
}
