//! A layer stores pixels, editable strokes or a placed image. The layer stack
//! blends them in the same order, but edits operate on different things.
//!
//! Raster painting changes individual pixels. That preserves pencil grain and
//! lets an eraser cut through part of a mark. Zooming in reveals the pixel grid.
//! Empty regions cost no tiles. Dense paintings cost more memory.
//!
//! Vector painting records a centerline, width and color for each path. The
//! renderer can redraw smooth curves at any zoom and the artist can move a
//! stroke after drawing. Erasing removes a whole path. This representation
//! cannot capture the changing grain or pressure of a textured raster brush.

use std::{collections::BTreeMap, sync::Arc};

use xilem::kurbo::{Point, Rect};

use super::{Blend, ColorSetId, InkPath, PlacedImage, vector_row};

pub const EDGE: u32 = 128;
pub const TILE_BYTES: usize = (EDGE * EDGE * 4) as usize;

/// Uniform fills stay four bytes until the next edit touches the tile.
#[derive(Clone, Debug, PartialEq)]
pub enum Tile {
    Solid([u8; 4]),
    Pixels(Arc<Vec<u8>>),
}

impl Default for Tile {
    fn default() -> Self {
        Self::Solid([0; 4])
    }
}

impl Tile {
    pub fn pixel(&self, offset: usize) -> [u8; 4] {
        match self {
            Self::Solid(color) => *color,
            Self::Pixels(data) => data[offset..offset + 4].try_into().unwrap(),
        }
    }

    /// Undo and the renderer can share the old pixels. Copy only when the
    /// first write would change a snapshot that another owner still needs.
    pub fn edit(&mut self) -> &mut [u8] {
        if let Self::Solid(color) = self {
            *self = Self::Pixels(Arc::new(color.repeat(TILE_BYTES / 4)));
        }
        let Self::Pixels(data) = self else {
            unreachable!()
        };
        Arc::make_mut(data).as_mut_slice()
    }

    pub fn compact(&mut self) {
        if let Self::Pixels(data) = self {
            let color: [u8; 4] = data[..4].try_into().unwrap();
            if data.as_chunks::<4>().0.iter().all(|p| *p == color) {
                *self = Self::Solid(color)
            }
        }
    }

    pub fn is_blank(&self) -> bool {
        matches!(self, Self::Solid([0, 0, 0, 0]))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LayerId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TileKey {
    pub x: i32,
    pub y: i32,
}

impl TileKey {
    /// Return the tile and byte offset. Euclidean division places x = -1
    /// at the last column of the tile immediately left of the origin.
    pub fn address(x: i32, y: i32) -> (Self, usize) {
        let edge = EDGE as i32;
        let key = Self {
            x: x.div_euclid(edge),
            y: y.div_euclid(edge),
        };
        let offset = (y.rem_euclid(edge) * edge + x.rem_euclid(edge)) * 4;
        (key, offset as usize)
    }

    pub fn rect(self) -> Rect {
        Rect::from_origin_size(
            (self.x as f64 * EDGE as f64, self.y as f64 * EDGE as f64),
            (EDGE as f64, EDGE as f64),
        )
    }
}

#[derive(Debug, Clone)]
pub enum LayerContent {
    /// A missing tile means transparent pixels, even outside the export frame.
    Raster(BTreeMap<TileKey, Tile>),
    /// Later paths cover earlier ones. History can share unchanged paths.
    Vector(Vec<Arc<InkPath>>),
    Image(PlacedImage),
    /// Organizes child layers beneath this header with shared visibility and folding.
    Folder {
        collapsed: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Layer {
    pub id: LayerId,
    pub name: String,
    /// Optional owning folder header above this layer in the stack.
    pub parent: Option<LayerId>,
    /// Optional project color set bound to this layer or folder.
    pub color_set: Option<ColorSetId>,
    pub visible: bool,
    pub locked: bool,
    pub alpha_locked: bool,
    /// Contributes boundaries when Fill samples reference layers. Does not affect rendering.
    pub fill_reference: bool,
    /// Masks this layer to the alpha of the nearest unclipped layer below it.
    pub clipped: bool,
    pub opacity: u8,
    /// Changes only when the raw layer image changes. UI caches can ignore
    /// opacity, ordering and edits to other layers. Never serialized.
    pub(crate) content_epoch: u64,
    pub content: LayerContent,
    pub blend: Blend,
}

impl Layer {
    pub fn new(id: LayerId) -> Self {
        Self {
            id,
            name: format!("Layer {}", id.0),
            parent: None,
            color_set: None,
            visible: true,
            locked: false,
            alpha_locked: false,
            fill_reference: false,
            clipped: false,
            opacity: 100,
            content_epoch: 0,
            content: LayerContent::Raster(BTreeMap::new()),
            blend: Blend::Normal,
        }
    }

    pub fn folder(id: LayerId) -> Self {
        Self {
            id,
            name: format!("Folder {}", id.0),
            parent: None,
            color_set: None,
            visible: true,
            locked: false,
            alpha_locked: false,
            fill_reference: false,
            clipped: false,
            opacity: 100,
            content_epoch: 0,
            content: LayerContent::Folder { collapsed: false },
            blend: Blend::Normal,
        }
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.content, LayerContent::Folder { .. })
    }

    pub fn folder_collapsed(&self) -> bool {
        matches!(self.content, LayerContent::Folder { collapsed: true })
    }

    pub fn image(&self) -> Option<&PlacedImage> {
        if let LayerContent::Image(image) = &self.content {
            Some(image)
        } else {
            None
        }
    }

    pub fn is_raster(&self) -> bool {
        matches!(self.content, LayerContent::Raster(_))
    }

    pub fn is_vector(&self) -> bool {
        matches!(self.content, LayerContent::Vector(_))
    }

    pub fn tile_count(&self) -> usize {
        match &self.content {
            LayerContent::Raster(t) => t.len(),
            LayerContent::Vector(_) | LayerContent::Folder { .. } => 0,
            LayerContent::Image(image) => image.data.data.len().div_ceil(TILE_BYTES),
        }
    }

    pub fn point_count(&self) -> usize {
        self.paths().iter().map(|p| p.points.len()).sum()
    }

    pub fn paths(&self) -> &[Arc<InkPath>] {
        match &self.content {
            LayerContent::Vector(paths) => paths,
            _ => &[],
        }
    }

    pub fn raster(&self) -> &BTreeMap<TileKey, Tile> {
        let LayerContent::Raster(map) = &self.content else {
            unreachable!("raster operation on paths")
        };
        map
    }

    pub fn raster_mut(&mut self) -> &mut BTreeMap<TileKey, Tile> {
        let LayerContent::Raster(map) = &mut self.content else {
            unreachable!("raster operation on paths")
        };
        map
    }

    pub fn composite(&self, mut pixel: [u8; 4], backdrop: [u8; 4]) -> [u8; 4] {
        pixel[3] = ((pixel[3] as u16 * self.opacity as u16 + 50) / 100) as u8;
        self.blend.apply(pixel, backdrop)
    }

    pub fn composite_clipped(&self, mut pixel: [u8; 4], backdrop: [u8; 4]) -> [u8; 4] {
        pixel[3] = ((pixel[3] as u16 * self.opacity as u16 + 50) / 100) as u8;
        self.blend.apply_clipped(pixel, backdrop)
    }

    pub fn pixel(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        let (key, offset) = TileKey::address(x, y);
        match &self.content {
            LayerContent::Image(image) => {
                Some(image.sample(
                    image.transform().inverse() * Point::new(x as f64 + 0.5, y as f64 + 0.5),
                ))
            }
            LayerContent::Raster(tiles) => Some(tiles.get(&key)?.pixel(offset)),
            LayerContent::Vector(paths) => {
                let mut pixel = [[0; 4]];
                vector_row(paths, x, y, &mut pixel, &mut [0]);
                Some(pixel[0])
            }
            LayerContent::Folder { .. } => None,
        }
    }
}
