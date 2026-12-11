use crate::document::Document;

use super::Edit;

struct PixelDelta {
    byte_offset: usize,
    before: [u8; 4],
    after: [u8; 4],
}

struct PixelChange {
    layer_id: u8,
    pixels: Vec<PixelDelta>,
}

impl PixelChange {
    fn write(&self, document: &mut Document, rgba: impl Fn(&PixelDelta) -> [u8; 4]) {
        let layer = document
            .get_layer_mut(self.layer_id)
            .expect("history action refers to an existing layer");

        for pixel in &self.pixels {
            let start = pixel.byte_offset;
            layer.buffer.data[start..start + 4].copy_from_slice(&rgba(pixel));
        }
    }
}

impl Edit for PixelChange {
    fn apply(&self, document: &mut Document) {
        self.write(document, |pixel| pixel.after);
    }

    fn undo(&self, document: &mut Document) {
        self.write(document, |pixel| pixel.before);
    }
}
