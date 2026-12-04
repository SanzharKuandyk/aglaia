use jiff::civil::DateTime;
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
