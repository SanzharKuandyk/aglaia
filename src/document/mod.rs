use jiff::{ZonedDateTime, civil::DateTime};
use xilem::masonry::accesskit::Uuid;

pub mod layer;

use layer::Layer;

pub struct Document {
    id: Uuid,
    name: String,
    layers: Vec<Layer>,
    created_at: DateTime,
    updated_at: DateTime,
}

impl Document {
    pub fn new(name: String, width: u32, height: u32) -> Self {
        let layer = Layer::new(1, width, height);
        let now: DateTime = ZonedDateTime::now().datetime();

        Self {
            id: Uuid::default(),
            name,
            layers: vec![layer],
            created_at: now,
            updated_at: now,
        }
    }

    pub fn get_layer(&self, id: u8) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }

    pub fn get_layer_mut(&mut self, id: u8) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }
}
