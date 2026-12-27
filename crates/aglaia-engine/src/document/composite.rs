//! The fill source and exporter share pixel coverage, compositing order,
//! clipping groups and signed tile addressing. Allocate scratch once per job.
use xilem::kurbo::Point;

use super::{EDGE, Layer, LayerContent, TileKey, layer_visible, vector_row};

pub(crate) struct Scanline {
    composite: Vec<[u8; 4]>,
    group: Vec<[u8; 4]>,
    vectors: Vec<[u8; 4]>,
    coverage: Vec<u8>,
}

impl Scanline {
    pub fn new(width: usize) -> Self {
        Self {
            composite: vec![[0; 4]; width],
            group: vec![[0; 4]; width],
            vectors: vec![[0; 4]; width],
            coverage: vec![0; width],
        }
    }

    pub fn render(&mut self, layers: &[Layer], x0: i32, y: i32, paper: [u8; 4]) -> &[[u8; 4]] {
        let Self {
            composite,
            group,
            vectors,
            coverage,
        } = self;
        composite.fill(paper);
        let mut index = 0;
        while index < layers.len() {
            let base = &layers[index];
            if base.is_folder() {
                index += 1;
                continue;
            }
            let mut end = index + 1;
            while end < layers.len() && layers[end].clipped && !layers[end].is_folder() {
                end += 1;
            }
            let children = &layers[index + 1..end];
            index = end;
            if !layer_visible(layers, base) || base.opacity == 0 {
                continue;
            }
            let has_visible_children = children
                .iter()
                .any(|c| layer_visible(layers, c) && c.opacity > 0);
            if !has_visible_children {
                composite_layer(base, x0, y, composite, vectors, coverage, false);
                continue;
            }
            // Render the base raw into an isolated group buffer, blend clipped
            // children inside its alpha, then composite the group once.
            group.fill([0; 4]);
            render_raw_layer(base, x0, y, group, vectors, coverage);
            for child in children
                .iter()
                .filter(|c| layer_visible(layers, c) && c.opacity > 0)
            {
                composite_layer(child, x0, y, group, vectors, coverage, true);
            }
            for (out, &src) in composite.iter_mut().zip(group.iter()) {
                if src[3] != 0 {
                    *out = base.composite(src, *out);
                }
            }
        }

        composite
    }
}

fn render_raw_layer(
    layer: &Layer,
    x0: i32,
    y: i32,
    target: &mut [[u8; 4]],
    vectors: &mut [[u8; 4]],
    coverage: &mut [u8],
) {
    let width = target.len();
    match &layer.content {
        LayerContent::Image(image) => {
            let inverse = image.transform().inverse();
            for (i, out) in target.iter_mut().enumerate() {
                let at = Point::new((x0 + i as i32) as f64 + 0.5, y as f64 + 0.5);
                *out = image.sample(inverse * at);
            }
        }
        LayerContent::Vector(paths) => {
            vector_row(paths, x0, y, vectors, coverage);
            target.copy_from_slice(vectors);
        }
        LayerContent::Raster(tiles) => {
            let mut start = 0;
            while start < width {
                let x = x0 + start as i32;
                let (key, offset) = TileKey::address(x, y);
                let end = width.min(start + EDGE as usize - x.rem_euclid(EDGE as i32) as usize);
                if let Some(tile) = tiles.get(&key) {
                    for (i, out) in target[start..end].iter_mut().enumerate() {
                        *out = tile.pixel(offset + i * 4);
                    }
                }
                start = end;
            }
        }
        LayerContent::Folder { .. } => {}
    }
}

fn composite_layer(
    layer: &Layer,
    x0: i32,
    y: i32,
    target: &mut [[u8; 4]],
    vectors: &mut [[u8; 4]],
    coverage: &mut [u8],
    clipped: bool,
) {
    let width = target.len();
    let combine = |src: [u8; 4], dst: [u8; 4]| {
        if clipped {
            layer.composite_clipped(src, dst)
        } else {
            layer.composite(src, dst)
        }
    };
    match &layer.content {
        LayerContent::Image(image) => {
            let inverse = image.transform().inverse();
            for (i, out) in target.iter_mut().enumerate() {
                let at = Point::new((x0 + i as i32) as f64 + 0.5, y as f64 + 0.5);
                let src = image.sample(inverse * at);
                if src[3] != 0 {
                    *out = combine(src, *out);
                }
            }
        }
        LayerContent::Vector(paths) => {
            vector_row(paths, x0, y, vectors, coverage);
            for (out, &src) in target.iter_mut().zip(vectors.iter()) {
                if src[3] != 0 {
                    *out = combine(src, *out);
                }
            }
        }
        LayerContent::Raster(tiles) => {
            let mut start = 0;
            while start < width {
                let x = x0 + start as i32;
                let (key, offset) = TileKey::address(x, y);
                let end = width.min(start + EDGE as usize - x.rem_euclid(EDGE as i32) as usize);
                if let Some(tile) = tiles.get(&key) {
                    for (i, out) in target[start..end].iter_mut().enumerate() {
                        let src = tile.pixel(offset + i * 4);
                        if src[3] != 0 {
                            *out = combine(src, *out);
                        }
                    }
                }
                start = end;
            }
        }
        LayerContent::Folder { .. } => {}
    }
}
