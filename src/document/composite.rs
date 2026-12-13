//! The fill source and exporter share pixel coverage, compositing order and
//! signed tile addressing. Allocate scratch once for the entire job.
use xilem::kurbo::Point;

use super::{EDGE, Layer, LayerContent, TileKey, vector_row};

pub(crate) struct Scanline {
    composite: Vec<[u8; 4]>,
    vectors: Vec<[u8; 4]>,
    coverage: Vec<u8>,
}

impl Scanline {
    pub fn new(width: usize) -> Self {
        Self {
            composite: vec![[0; 4]; width],
            vectors: vec![[0; 4]; width],
            coverage: vec![0; width],
        }
    }

    pub fn render(&mut self, layers: &[Layer], x0: i32, y: i32, paper: [u8; 4]) -> &[[u8; 4]] {
        let Self {
            composite,
            vectors,
            coverage,
        } = self;
        let width = composite.len();
        composite.fill(paper);
        for layer in layers
            .iter()
            .filter(|layer| layer.visible && layer.opacity > 0)
        {
            match &layer.content {
                LayerContent::Image(image) => {
                    let inverse = image.transform().inverse();
                    for (i, out) in composite.iter_mut().enumerate() {
                        let at = Point::new((x0 + i as i32) as f64 + 0.5, y as f64 + 0.5);
                        let src = image.sample(inverse * at);
                        if src[3] != 0 {
                            *out = layer.composite(src, *out);
                        }
                    }
                }
                LayerContent::Vector(paths) => {
                    vector_row(paths, x0, y, vectors, coverage);
                    for (out, &src) in composite.iter_mut().zip(vectors.iter()) {
                        if src[3] != 0 {
                            *out = layer.composite(src, *out);
                        }
                    }
                }
                LayerContent::Raster(tiles) => {
                    let mut start = 0;
                    while start < width {
                        let x = x0 + start as i32;
                        let (key, offset) = TileKey::address(x, y);
                        let end =
                            width.min(start + EDGE as usize - x.rem_euclid(EDGE as i32) as usize);
                        if let Some(tile) = tiles.get(&key) {
                            for (i, out) in composite[start..end].iter_mut().enumerate() {
                                let src = tile.pixel(offset + i * 4);
                                if src[3] != 0 {
                                    *out = layer.composite(src, *out);
                                }
                            }
                        }
                        start = end;
                    }
                }
            }
        }

        composite
    }
}
