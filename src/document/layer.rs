use xilem::masonry::imaging::RgbaImage;

pub struct Layer {
    pub id: u8,
    pub name: String,
    pub buffer: RgbaImage,
    pub opacity: u8,
    pub visibility: bool,
}

impl Layer {
    pub fn new(id: u8, width: u32, height: u32) -> Self {
        Self {
            id: 1,
            name: Self::layer_default_name(id),
            buffer: RgbaImage::new(width, height),
            opacity: 100,
            visibility: true,
        }
    }

    pub fn layer_default_name(id: u8) -> String {
        format!("Layer {}", id)
    }
}
