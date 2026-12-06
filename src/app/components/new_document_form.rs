use xilem::WidgetView;
use xilem::view::{flex_col, label, text_input};

#[derive(Default)]
pub struct NewDocumentForm {
    pub name: String,
    pub width: String,
    pub height: String,
}

impl NewDocumentForm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn content(&mut self) -> impl WidgetView<Self> + use<> {
        flex_col((
            label("Document name"),
            text_input(self.name.clone(), |form: &mut Self, text| {
                form.name = text;
            }),
            label("Width (px)"),
            text_input(self.width.clone(), |form: &mut Self, text| {
                form.width = text;
            }),
            label("Height (px)"),
            text_input(self.height.clone(), |form: &mut Self, text| {
                form.height = text;
            }),
        ))
    }
}
