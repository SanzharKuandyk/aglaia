use xilem::masonry::accesskit::Uuid;
use xilem::masonry::imaging::RgbaImage;

pub struct Layer {
    pub id: Uuid,
    pub buffer: RgbaImage,
    pub opacity: u8,
    pub name: String,
    pub visibility: bool,
}
