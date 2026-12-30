//! A document owns the artwork. Its frame defines the rectangle to export.
//! Infinite mode lets artists paint past that rectangle with signed tile
//! coordinates. It still enforces a tile budget and a finite coordinate range.
//! Zoom, pan and tool choices live outside the document, so navigating or
//! adjusting a brush cannot change the pixels saved to disk.

use xilem::kurbo::Rect;

mod blend;
mod composite;
pub mod image;
mod layer;
mod palette;
mod resolution;
mod vector;

pub use blend::{Blend, BlendGroup};
pub(crate) use composite::Scanline;
pub use image::{PlacedImage, Placement};
pub use layer::{EDGE, Layer, LayerContent, LayerId, TILE_BYTES, Tile, TileKey};
pub use palette::{
    ColorSet, ColorSetId, DEFAULT_LAYER_EXTRACT_COUNT, MAX_COLOR_SETS, MAX_SET_SWATCHES,
    MAX_USED_COLORS, validate_name as validate_color_set_name,
};
pub use resolution::Resolution;
pub use vector::{InkPath, MAX_PATH_POINTS, MAX_PATHS, MAX_POINTS, ink_outline, vector_row};

pub const MAX_SIDE: u32 = 8192;
/// Safety ceiling on total layers. The layer `Vec` grows dynamically on demand
/// (doubling capacity only when needed) while `MAX_TILES` bounds raster memory.
pub const MAX_LAYERS: usize = 512;
pub const MAX_TILES: usize = 8192;
pub const MAX_NAME: usize = 96;

/// Whether a layer is effectively visible once its owning folder's visibility is applied.
pub(crate) fn layer_visible(layers: &[Layer], layer: &Layer) -> bool {
    layer.visible
        && layer.parent.is_none_or(|folder_id| {
            layers
                .iter()
                .find(|candidate| candidate.id == folder_id)
                .is_none_or(|folder| folder.visible)
        })
}

/// Exclusive end index of the clipping group anchored at `base_index`.
/// Clipped layers only attach to siblings within the same folder (or top-level).
pub fn clip_group_end(layers: &[Layer], base_index: usize) -> usize {
    let Some(base) = layers.get(base_index) else {
        return base_index;
    };
    let mut end = base_index + 1;
    while end < layers.len()
        && layers[end].clipped
        && !layers[end].is_folder()
        && layers[end].parent == base.parent
    {
        end += 1;
    }
    end
}

// Keep far-away transforms and long coordinates numerically stable on GPU.
pub const WORLD_LIMIT: i32 = 1 << 26;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub infinite: bool,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub resolution: Resolution,
    pub frame: Frame,
    pub layers: Vec<Layer>,
    pub color_sets: Vec<ColorSet>,
}

impl Document {
    pub fn new(name: String, width: u32, height: u32) -> Result<Self, &'static str> {
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err("Width and height must be 1–8192 px");
        }
        if name.trim().is_empty() || name.len() > MAX_NAME || name.chars().any(char::is_control) {
            return Err("Enter a name of 1–96 bytes without control characters");
        }
        Ok(Self {
            name,
            width,
            height,
            resolution: Resolution::default(),
            frame: Frame::default(),
            layers: vec![Layer::new(LayerId(1))],
            color_sets: Vec::new(),
        })
    }

    pub fn color_set(&self, id: ColorSetId) -> Option<&ColorSet> {
        self.color_sets.iter().find(|set| set.id == id)
    }

    pub fn next_color_set_id(&self) -> ColorSetId {
        let next = self
            .color_sets
            .iter()
            .map(|set| set.id.0)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        ColorSetId(next)
    }

    /// Return the effective color set for `layer_id` and whether it was inherited
    /// from the layer's owning folder.
    pub fn effective_color_set(&self, layer_id: LayerId) -> Option<(&ColorSet, bool)> {
        let layer = self.layer(layer_id)?;
        if let Some(set_id) = layer.color_set
            && let Some(set) = self.color_set(set_id)
        {
            return Some((set, false));
        }
        let folder_id = layer.parent?;
        let set_id = self.layer(folder_id)?.color_set?;
        self.color_set(set_id).map(|set| (set, true))
    }

    pub fn extract_layer_colors(&self, layer_id: LayerId, max: usize) -> Vec<[u8; 3]> {
        palette::extract_layer_colors(self, layer_id, max)
    }

    pub fn extract_project_colors(&self, max: usize) -> Vec<[u8; 3]> {
        palette::extract_project_colors(self, max)
    }

    pub fn frame_rect(&self) -> Rect {
        Rect::from_origin_size(
            (self.frame.x as f64, self.frame.y as f64),
            (self.width as f64, self.height as f64),
        )
    }

    pub fn paint_bounds(&self) -> Rect {
        if self.frame.infinite {
            let n = f64::from(WORLD_LIMIT);
            Rect::new(-n, -n, n, n)
        } else {
            self.frame_rect()
        }
    }

    pub fn tile_count(&self) -> usize {
        self.layers.iter().map(|l| l.tile_count()).sum()
    }

    pub fn point_count(&self) -> usize {
        self.layers.iter().map(Layer::point_count).sum()
    }

    pub fn layer(&self, id: LayerId) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }

    pub(crate) fn layer_mut(&mut self, id: LayerId) -> &mut Layer {
        self.layers
            .iter_mut()
            .find(|l| l.id == id)
            .expect("session targets a live layer")
    }

    /// Whether a layer is effectively visible, including its owning folder's visibility.
    pub fn is_layer_visible(&self, layer: &Layer) -> bool {
        layer_visible(&self.layers, layer)
    }

    /// Whether a layer is effectively locked, including its owning folder's lock.
    pub fn is_layer_locked(&self, layer: &Layer) -> bool {
        layer.locked
            || layer
                .parent
                .is_some_and(|folder_id| self.layer(folder_id).is_some_and(|folder| folder.locked))
    }

    /// Count of child layers belonging to `folder_id`.
    pub fn folder_child_count(&self, folder_id: LayerId) -> usize {
        self.layers
            .iter()
            .filter(|layer| layer.parent == Some(folder_id))
            .count()
    }

    /// Contiguous range `[start..=folder_index]` spanning a folder's children and its header.
    pub fn folder_block(&self, folder_index: usize) -> std::ops::Range<usize> {
        let Some(folder) = self.layers.get(folder_index) else {
            return folder_index..folder_index;
        };
        if !folder.is_folder() {
            return folder_index..(folder_index + 1);
        }
        let id = folder.id;
        let mut start = folder_index;
        while start > 0 && self.layers[start - 1].parent == Some(id) {
            start -= 1;
        }
        start..(folder_index + 1)
    }

    /// Whether the layer at `index` currently has an unclipped drawable base
    /// below it within the same folder (or top-level).
    pub fn is_clipped(&self, index: usize) -> bool {
        index > 0
            && self
                .layers
                .get(index)
                .is_some_and(|l| l.clipped && !l.is_folder())
            && !self.layers[index - 1].is_folder()
            && self.layers[index - 1].parent == self.layers[index].parent
    }

    /// Composite visible layers over the same white paper as the canvas,
    /// including clipping groups, folder visibility and blend modes.
    pub fn sample(&self, x: i32, y: i32) -> [u8; 4] {
        let mut color = [255; 4];
        let mut index = 0;
        while index < self.layers.len() {
            let base = &self.layers[index];
            if base.is_folder() {
                index += 1;
                continue;
            }
            let end = clip_group_end(&self.layers, index);
            let children = &self.layers[index + 1..end];
            index = end;
            if !self.is_layer_visible(base) || base.opacity == 0 {
                continue;
            }
            let Some(mut group) = base.pixel(x, y) else {
                continue;
            };
            if group[3] == 0 {
                continue;
            }
            for child in children
                .iter()
                .filter(|c| self.is_layer_visible(c) && c.opacity > 0)
            {
                if let Some(pixel) = child.pixel(x, y)
                    && pixel[3] != 0
                {
                    group = child.composite_clipped(pixel, group);
                }
            }
            color = base.composite(group, color);
        }
        color
    }
}
