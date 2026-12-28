use std::collections::BTreeMap;

use xilem::{kurbo::Point, peniko::ImageData};

use crate::document::{
    EDGE, Layer, LayerContent, LayerId, MAX_LAYERS, MAX_TILES, PlacedImage, Placement, Tile,
    TileKey,
};

use super::{Change, Session, Tool};

impl Session {
    pub fn paste_image(&mut self, data: ImageData) -> Result<(), &'static str> {
        if self.drawing() {
            return Err("Finish the current stroke first");
        }
        if self.has_draft() {
            self.commit_drafts()?;
        }
        if self.document.layers.len() >= MAX_LAYERS {
            return Err("Maximum layer limit reached");
        }
        let image = PlacedImage::centered(data, self.document.frame_rect());
        if !image.valid() {
            return Err("Unsupported image or dimensions");
        }
        let id = LayerId(self.next_id);
        let mut layer = Layer::new(id);
        layer.name = format!("Image {}", id.0);
        layer.content = LayerContent::Image(image);
        if layer.tile_count() + self.document.tile_count() > MAX_TILES {
            return Err("Image exceeds the document memory limit");
        }
        let current = self.current_layer();
        let (index, parent) = if current.is_folder() {
            (self.index(), Some(current.id))
        } else {
            (self.index() + 1, current.parent)
        };
        layer.parent = parent;
        if let Some(folder_id) = parent
            && let Some(folder) = self.document.layers.iter_mut().find(|l| l.id == folder_id)
            && let LayerContent::Folder { collapsed } = &mut folder.content
        {
            *collapsed = false;
        }
        self.next_id += 1;
        self.set_selection("Deselect", None);
        self.apply(
            "Paste image",
            Change::Layer {
                index,
                detached: Some(layer),
                previous: id,
            },
        );
        self.tool = Tool::Object;
        Ok(())
    }

    fn editable_image(&self) -> Result<&PlacedImage, &'static str> {
        self.require_editable()?;
        if self.drawing() || !self.document.is_layer_visible(self.current_layer()) {
            return Err("Select a visible image layer");
        }
        self.current_layer().image().ok_or("Select an image layer")
    }

    pub fn transform_image(&mut self, placement: Placement) -> Result<(), &'static str> {
        let mut image = self.editable_image()?.clone();
        if image.placement == placement {
            return Ok(());
        }
        image.placement = placement;
        if !image.valid() {
            return Err("Transform exceeds canvas limits");
        }
        self.apply("Transform image", Change::Placement(self.active, placement));
        Ok(())
    }

    pub fn prepare_rasterize(&self) -> Result<RasterJob, &'static str> {
        Ok(RasterJob {
            image: self.editable_image()?.clone(),
            available: MAX_TILES
                .saturating_sub(self.document.tile_count())
                .saturating_add(self.current_layer().tile_count()),
        })
    }

    pub fn install_raster(&mut self, tiles: BTreeMap<TileKey, Tile>) -> Result<(), &'static str> {
        self.editable_image()?;
        if tiles.len() + self.document.tile_count() - self.current_layer().tile_count() > MAX_TILES
        {
            return Err("Layer exceeds the document memory limit");
        }
        self.apply(
            "Rasterize image",
            Change::Content(self.active, LayerContent::Raster(tiles)),
        );
        self.tool = Tool::Brush;
        Ok(())
    }
}

/// Bake the image once on the workspace thread. Preserve areas outside the
/// export frame so changing the canvas size can reveal them again.
pub struct RasterJob {
    image: PlacedImage,
    available: usize,
}

impl RasterJob {
    pub fn run(self) -> Result<BTreeMap<TileKey, Tile>, &'static str> {
        let transform = self.image.transform();
        let inverse = transform.inverse();
        let bounds = transform.transform_rect_bbox(self.image.rect()).expand();
        let (min, _) = TileKey::address(bounds.x0 as i32, bounds.y0 as i32);
        let (max, _) = TileKey::address(bounds.x1 as i32 - 1, bounds.y1 as i32 - 1);
        let count = (max.x - min.x + 1) as usize * (max.y - min.y + 1) as usize;
        if count > self.available {
            return Err("Scale the image down before rasterizing");
        }
        let mut tiles = BTreeMap::new();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let key = TileKey { x, y };
                let mut tile = Tile::default();
                for (i, pixel) in tile.edit().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let col = x * EDGE as i32 + (i as u32 % EDGE) as i32;
                    let row = y * EDGE as i32 + (i as u32 / EDGE) as i32;
                    let point = Point::new(col as f64 + 0.5, row as f64 + 0.5);
                    pixel.copy_from_slice(&self.image.sample(inverse * point));
                }
                tile.compact();
                if !tile.is_blank() {
                    tiles.insert(key, tile);
                }
            }
        }
        Ok(tiles)
    }
}
