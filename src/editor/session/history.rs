use super::Document;
use super::Edit;

#[derive(Default)]
pub struct History {
    undo: Vec<Box<dyn Edit>>,
    redo: Vec<Box<dyn Edit>>,
}

impl History {
    pub fn execute(&mut self, document: &mut Document, action: impl Edit + 'static) {
        action.apply(document);
        self.record_applied(action);
    }

    pub fn record_applied(&mut self, action: impl Edit + 'static) {
        self.undo.push(Box::new(action));
        self.redo.clear();
    }

    pub fn undo(&mut self, document: &mut Document) {
        if let Some(action) = self.undo.pop() {
            action.undo(document);
            self.redo.push(action);
        }
    }

    pub fn redo(&mut self, document: &mut Document) {
        if let Some(action) = self.redo.pop() {
            action.apply(document);
            self.undo.push(action);
        }
    }
}
