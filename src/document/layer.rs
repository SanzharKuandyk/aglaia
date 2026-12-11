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

    pub fn update_image_buffer(&mut self, x: u32, y: u32) {
        if x < self.buffer.width && y < self.buffer.height {
            let offset = (y as usize * self.buffer.width as usize + x as usize) * 4;
            self.buffer.data[offset..offset + 4].copy_from_slice(&[0, 0, 0, 255]);
        }
    }

    pub fn layer_default_name(id: u8) -> String {
        format!("Layer {}", id)
    }
}
