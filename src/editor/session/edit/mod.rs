use super::Document;

// basically edit actions unified to the area/target they edit
pub mod document;
pub mod layers;
pub mod pixels;
pub mod transformers;

pub struct EditContext<'a> {
    pub document: &'a mut Document,
    pub active_layer: &'a mut u8,
}

// I did not really wanted to use enum, trait feels right, but who knows
pub trait Edit {
    fn apply(&self, ctx: &mut EditContext<'_>);
    fn undo(&self, ctx: &mut EditContext<'_>);
}
