// One editor tab = session = active document

pub use crate::document::Document;

pub struct Session {
    document: Document,
}

impl Session {
    pub fn new(name: String, width: u32, height: u32) -> Self {
        Self {
            document: Document::new(name, width, height),
        }
    }
}
