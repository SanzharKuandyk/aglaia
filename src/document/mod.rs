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
}
