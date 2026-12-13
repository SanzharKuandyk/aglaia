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
mod vector;

pub use blend::Blend;
pub(crate) use composite::Scanline;
pub use image::{PlacedImage, Placement};
pub use layer::{EDGE, Layer, LayerContent, LayerId, TILE_BYTES, Tile, TileKey};
pub use vector::{InkPath, MAX_PATH_POINTS, MAX_PATHS, MAX_POINTS, vector_row};

pub const MAX_SIDE: u32 = 8192;
pub const MAX_LAYERS: usize = 32;
pub const MAX_TILES: usize = 4096;
pub const MAX_NAME: usize = 96;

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
    pub(crate) name: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub frame: Frame,
    pub(crate) layers: Vec<Layer>,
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
            frame: Frame::default(),
            layers: vec![Layer::new(LayerId(1))],
        })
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

    /// Composite visible layers over the same white paper as the canvas.
    pub fn sample(&self, x: i32, y: i32) -> [u8; 4] {
        self.layers
            .iter()
            .filter(|l| l.visible)
            .fold([255; 4], |color, layer| {
                layer
                    .pixel(x, y)
                    .map_or(color, |pixel| layer.composite(pixel, color))
            })
    }
}
