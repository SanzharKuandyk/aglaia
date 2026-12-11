use super::Document;

// basically edit actions unified to the area/target they edit
pub mod document;
pub mod layers;
pub mod pixels;
pub mod transformers;

// I did not really wanted to use enum, trait feels right, but who knows
pub trait Edit {
    fn apply(&self, document: &mut Document);
    fn undo(&self, document: &mut Document);
}
