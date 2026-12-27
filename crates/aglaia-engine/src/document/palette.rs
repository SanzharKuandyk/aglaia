//! Project-bound named color sets and dominant-color extraction.
//!
//! A document stores planned swatch groups (e.g. Skin, Hair, Armor) that travel
//! with the `.insomnia` file. Any layer or folder can optionally bind to one set;
//! child layers inherit their owning folder's bound set automatically.

use std::collections::BTreeMap;

use super::{Document, Layer, LayerContent, LayerId, MAX_NAME, TILE_BYTES, Tile};

/// Safety ceiling on named color sets per document.
pub const MAX_COLOR_SETS: usize = 32;
/// Safety ceiling on swatches per color set.
pub const MAX_SET_SWATCHES: usize = 16;
/// Default number of dominant swatches extracted from a single layer or folder.
pub const DEFAULT_LAYER_EXTRACT_COUNT: usize = 8;
/// Maximum number of recently used project colors kept in the Color Sheet.
pub const MAX_USED_COLORS: usize = 12;

/// Ignore translucent fringes when ranking dominant colors.
const MIN_SAMPLE_ALPHA: u8 = 96;
/// Quantize each 8-bit channel to 5 bits so antialiased edges merge into one bucket.
const CHANNEL_SHIFT: u8 = 3;
/// Sample every 4th pixel inside dense raster tiles for fast extraction.
const RASTER_STRIDE: usize = 4;
/// Equivalent sample count for a uniform `Tile::Solid` so it weighs the same as a sampled pixel tile.
const SOLID_TILE_WEIGHT: u64 = (TILE_BYTES / 4 / RASTER_STRIDE) as u64;
/// Target sample budget when extracting colors from placed images.
const IMAGE_SAMPLE_BUDGET: usize = 2048;
/// Squared Euclidean distance in sRGB below which two swatches look identical.
const MIN_DIST_SQ: i32 = 26 * 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColorSetId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorSet {
    pub id: ColorSetId,
    pub name: String,
    pub colors: Vec<[u8; 3]>,
}

impl ColorSet {
    pub fn new(id: ColorSetId, name: String, colors: Vec<[u8; 3]>) -> Result<Self, &'static str> {
        validate_name(&name)?;
        if colors.len() > MAX_SET_SWATCHES {
            return Err("Color set can hold at most 16 colors");
        }
        Ok(Self { id, name, colors })
    }
}

pub fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() || name.len() > MAX_NAME || name.chars().any(char::is_control) {
        return Err("Enter a color set name of 1–96 bytes without control characters");
    }
    Ok(())
}

/// Extract up to `max` visually distinct dominant colors from a single layer
/// (or across all child layers when `layer_id` refers to a folder).
pub(crate) fn extract_layer_colors(doc: &Document, layer_id: LayerId, max: usize) -> Vec<[u8; 3]> {
    if max == 0 {
        return Vec::new();
    }
    let Some(target) = doc.layer(layer_id) else {
        return Vec::new();
    };
    let mut bins = ColorBins::default();
    if target.is_folder() {
        for child in &doc.layers {
            if child.parent == Some(layer_id) && child.visible {
                bins.sample_layer(child);
            }
        }
    } else {
        bins.sample_layer(target);
    }
    bins.top_distinct(max)
}

/// Extract up to `max` visually distinct dominant colors across all visible layers.
pub(crate) fn extract_project_colors(doc: &Document, max: usize) -> Vec<[u8; 3]> {
    if max == 0 {
        return Vec::new();
    }
    let mut bins = ColorBins::default();
    for layer in &doc.layers {
        if !layer.is_folder() && doc.is_layer_visible(layer) {
            bins.sample_layer(layer);
        }
    }
    bins.top_distinct(max)
}

/// Coarse 5-bit-per-channel histogram that merges antialiased fringes before
/// ranking and deduplicating final representative RGB colors.
#[derive(Default)]
struct ColorBins {
    buckets: BTreeMap<u16, (u64, u64, u64, u64)>,
}

impl ColorBins {
    fn record(&mut self, [r, g, b, a]: [u8; 4], weight: u64) {
        if a < MIN_SAMPLE_ALPHA || weight == 0 {
            return;
        }
        let key = ((u16::from(r >> CHANNEL_SHIFT)) << 10)
            | ((u16::from(g >> CHANNEL_SHIFT)) << 5)
            | u16::from(b >> CHANNEL_SHIFT);
        let entry = self.buckets.entry(key).or_insert((0, 0, 0, 0));
        entry.0 += u64::from(r) * weight;
        entry.1 += u64::from(g) * weight;
        entry.2 += u64::from(b) * weight;
        entry.3 += weight;
    }

    fn sample_layer(&mut self, layer: &Layer) {
        match &layer.content {
            LayerContent::Raster(tiles) => {
                for tile in tiles.values() {
                    match tile {
                        Tile::Solid(px) => self.record(*px, SOLID_TILE_WEIGHT),
                        Tile::Pixels(data) => {
                            let pixels = data.as_chunks::<4>().0;
                            for px in pixels.iter().step_by(RASTER_STRIDE) {
                                self.record(*px, 1);
                            }
                        }
                    }
                }
            }
            LayerContent::Vector(paths) => {
                for path in paths {
                    self.record(path.color, path.points.len().max(1) as u64);
                }
            }
            LayerContent::Image(image) => {
                let pixels = image.data.data.as_ref().as_chunks::<4>().0;
                let step = (pixels.len() / IMAGE_SAMPLE_BUDGET).max(1);
                for px in pixels.iter().step_by(step) {
                    self.record(*px, 1);
                }
            }
            LayerContent::Folder { .. } => {}
        }
    }

    fn top_distinct(self, max: usize) -> Vec<[u8; 3]> {
        let mut ranked: Vec<([u8; 3], u64)> = self
            .buckets
            .into_values()
            .filter(|(_, _, _, w)| *w > 0)
            .map(|(r, g, b, w)| {
                (
                    [
                        ((r + w / 2) / w) as u8,
                        ((g + w / 2) / w) as u8,
                        ((b + w / 2) / w) as u8,
                    ],
                    w,
                )
            })
            .collect();
        ranked.sort_by_key(|a| std::cmp::Reverse(a.1));

        let mut picked: Vec<[u8; 3]> = Vec::with_capacity(max);
        for (rgb, _) in ranked {
            if picked.len() >= max {
                break;
            }
            let distinct = picked.iter().all(|other| {
                let dr = i32::from(rgb[0]) - i32::from(other[0]);
                let dg = i32::from(rgb[1]) - i32::from(other[1]);
                let db = i32::from(rgb[2]) - i32::from(other[2]);
                dr * dr + dg * dg + db * db >= MIN_DIST_SQ
            });
            if distinct {
                picked.push(rgb);
            }
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::document::{Document, TILE_BYTES, Tile, TileKey};

    use super::{ColorBins, RASTER_STRIDE, SOLID_TILE_WEIGHT};

    #[test]
    fn solid_tile_weight_matches_sampled_pixel_tile() {
        let mut bins = ColorBins::default();
        let mut doc = Document::new("Weights".into(), 256, 128).unwrap();
        let layer = &mut doc.layers[0];
        let red = [220, 40, 40, 255];
        let blue = [40, 80, 220, 255];
        layer
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, Tile::Solid(red));
        layer.raster_mut().insert(
            TileKey { x: 1, y: 0 },
            Tile::Pixels(Arc::new(blue.repeat(TILE_BYTES / 4))),
        );

        bins.sample_layer(layer);
        let red_entry = bins
            .buckets
            .values()
            .find(|(r, _, _, _)| *r == 220 * SOLID_TILE_WEIGHT);
        let expected = (TILE_BYTES / 4 / RASTER_STRIDE) as u64;
        assert_eq!(SOLID_TILE_WEIGHT, expected);
        assert!(red_entry.is_some());
        assert!(bins.buckets.values().all(|(_, _, _, w)| *w == expected));
    }
}
