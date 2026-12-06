// Edit history (making this a module might be a bad idea, rethink later)

pub use crate::edit::EditAction;

pub struct EditHistory {
    actions: Vec<EditAction>,
}
