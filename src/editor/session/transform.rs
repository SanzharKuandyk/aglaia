//! Lift a raster selection (or whole raster layer) into a live free-transform
//! overlay, sharing the exact transform box and bilinear sampler as placed images.

use std::sync::Arc;

use xilem::{
    kurbo::{Affine, Point, Rect, Vec2},
    peniko::{Blob, ImageAlphaType, ImageData, ImageFormat},
};

use crate::{
    brush::over,
    document::{LayerId, MAX_TILES, PlacedImage, Placement, TileKey, image::rgba_len},
    editor::Selection,
};

use super::{
    Session,
    history::{Change, Patch},
};

pub struct FloatingSelection {
    pub layer: LayerId,
    pub image: PlacedImage,
    pub scale_x: f64,
    pub scale_y: f64,
    pub flip_x: bool,
    pub flip_y: bool,
    original: Placement,
    original_selection: Option<Selection>,
    cut_before: Patch,
}

impl FloatingSelection {
    pub fn original_selection(&self) -> Option<&Selection> {
        self.original_selection.as_ref()
    }

    pub fn mask_transform(&self, placement: Placement, scale_x: f64, scale_y: f64) -> Affine {
        let origin = self.original.center - self.image.rect().center().to_vec2();
        self.preview_transform(placement, scale_x, scale_y) * Affine::translate(-origin.to_vec2())
    }

    /// Unflipped transform of the selection cage used for handle placement.
    pub fn box_transform(&self) -> Affine {
        self.box_transform_for(self.image.placement, self.scale_x, self.scale_y)
    }

    pub fn box_transform_for(&self, placement: Placement, scale_x: f64, scale_y: f64) -> Affine {
        Affine::translate(placement.center.to_vec2())
            * Affine::rotate(placement.angle)
            * Affine::scale_non_uniform(scale_x, scale_y)
            * Affine::translate(-self.image.rect().center().to_vec2())
    }

    pub fn transform(&self) -> Affine {
        self.preview_transform(self.image.placement, self.scale_x, self.scale_y)
    }

    pub fn preview_transform(&self, placement: Placement, scale_x: f64, scale_y: f64) -> Affine {
        let sx = if self.flip_x { -scale_x } else { scale_x };
        let sy = if self.flip_y { -scale_y } else { scale_y };
        Affine::translate(placement.center.to_vec2())
            * Affine::rotate(placement.angle)
            * Affine::scale_non_uniform(sx, sy)
            * Affine::translate(-self.image.rect().center().to_vec2())
    }

    pub fn unchanged(&self) -> bool {
        !self.flip_x
            && !self.flip_y
            && (self.scale_x - 1.).abs() < 1e-6
            && (self.scale_y - 1.).abs() < 1e-6
            && self.image.placement == self.original
    }
}

impl Session {
    pub fn floating(&self) -> Option<&FloatingSelection> {
        self.floating.as_ref()
    }

    pub fn floating_mut(&mut self) -> Option<&mut FloatingSelection> {
        self.floating.as_mut()
    }

    /// Lift painted pixels inside the active selection (or the entire active
    /// raster layer when no selection exists) into a live transform box.
    pub fn begin_transform(&mut self) -> Result<(), &'static str> {
        if self.floating.is_some() {
            return Ok(());
        }
        if self.liquify.is_some() {
            self.cancel_liquify();
        }
        if self.drawing() {
            return Err("Finish the current stroke first");
        }
        self.require_editable()?;
        let layer = self.current_layer();
        if !layer.is_raster() {
            return Err("Choose a raster layer to transform pixels");
        }
        if !self.document.is_layer_visible(layer) {
            return Err("Show the selected layer before transforming");
        }
        if layer.alpha_locked {
            return Err("Unlock transparency before transforming");
        }

        let bounds = self
            .selection
            .as_ref()
            .map_or(self.document.paint_bounds(), |s| {
                s.bounds.intersect(self.document.paint_bounds())
            });
        let lasso = self.selection.as_ref().filter(|s| s.polygon().is_some());

        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for (&key, tile) in layer.raster() {
            let overlap = key.rect().intersect(bounds);
            if overlap.area() == 0. {
                continue;
            }
            for y in overlap.y0 as i32..overlap.y1 as i32 {
                let (_, start) = TileKey::address(overlap.x0 as i32, y);
                let width = overlap.width() as i32;
                for i in 0..width {
                    let x = overlap.x0 as i32 + i;
                    if lasso.is_some_and(|s| !s.contains(x, y)) {
                        continue;
                    }
                    if tile.pixel(start + i as usize * 4)[3] != 0 {
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
            }
        }
        if min_x > max_x || min_y > max_y {
            return Err("No painted pixels to transform");
        }

        let width = (max_x - min_x + 1) as u32;
        let height = (max_y - min_y + 1) as u32;
        let Some(len) = rgba_len(width, height) else {
            return Err("Selection too large to transform");
        };
        let mut pixels = vec![0u8; len];
        let mut cut_before = Patch::new();
        let crop = Rect::new(
            f64::from(min_x),
            f64::from(min_y),
            f64::from(max_x + 1),
            f64::from(max_y + 1),
        );
        let layer_id = self.active;
        let layer_mut = self.document.layer_mut(layer_id);
        let keys: Vec<_> = layer_mut
            .raster()
            .keys()
            .copied()
            .filter(|key| key.rect().intersect(crop).area() > 0.)
            .collect();
        for key in keys {
            let overlap = key.rect().intersect(crop);
            let old = layer_mut
                .raster()
                .get(&key)
                .expect("collected key exists")
                .clone();
            let mut next = old.clone();
            let mut changed = false;
            for y in overlap.y0 as i32..overlap.y1 as i32 {
                let (_, start) = TileKey::address(overlap.x0 as i32, y);
                let span = &mut next.edit()[start..start + overlap.width() as usize * 4];
                for (i, pixel) in span.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let x = overlap.x0 as i32 + i as i32;
                    if pixel[3] == 0 || lasso.is_some_and(|s| !s.contains(x, y)) {
                        continue;
                    }
                    let dst_i = ((y - min_y) as usize * width as usize + (x - min_x) as usize) * 4;
                    pixels[dst_i..dst_i + 4].copy_from_slice(pixel);
                    *pixel = [0; 4];
                    changed = true;
                }
            }
            if changed {
                cut_before.insert(key, Some(old));
                next.compact();
                if next.is_blank() {
                    layer_mut.raster_mut().remove(&key);
                } else {
                    layer_mut.raster_mut().insert(key, next);
                }
            }
        }
        layer_mut.content_epoch += 1;

        let placement = Placement {
            center: Point::new(
                f64::from(min_x) + f64::from(width) * 0.5,
                f64::from(min_y) + f64::from(height) * 0.5,
            ),
            scale: 1.,
            angle: 0.,
        };
        let image = PlacedImage {
            data: ImageData {
                data: Blob::new(Arc::new(pixels)),
                width,
                height,
                format: ImageFormat::Rgba8,
                alpha_type: ImageAlphaType::Alpha,
            },
            placement,
        };
        let original_selection = self.selection.take();
        self.floating = Some(FloatingSelection {
            layer: layer_id,
            image,
            scale_x: 1.,
            scale_y: 1.,
            flip_x: false,
            flip_y: false,
            original: placement,
            original_selection,
            cut_before,
        });
        Ok(())
    }

    pub fn flip_floating(&mut self, horizontal: bool) {
        if let Some(floating) = &mut self.floating {
            if horizontal {
                floating.flip_x = !floating.flip_x;
            } else {
                floating.flip_y = !floating.flip_y;
            }
        }
    }

    pub fn nudge_floating(&mut self, delta: Vec2) {
        if let Some(floating) = &mut self.floating {
            floating.image.placement.center += delta;
        }
    }

    pub fn reset_floating(&mut self) {
        if let Some(floating) = &mut self.floating {
            floating.image.placement = floating.original;
            floating.scale_x = 1.;
            floating.scale_y = 1.;
            floating.flip_x = false;
            floating.flip_y = false;
        }
    }

    pub fn cancel_transform(&mut self) {
        let Some(floating) = self.floating.take() else {
            return;
        };
        Change::Pixels(floating.layer, floating.cut_before)
            .exchange(&mut self.document, &mut self.active);
        self.selection = floating.original_selection;
    }

    pub fn commit_transform(&mut self) -> Result<(), &'static str> {
        let Some(floating) = self.floating.take() else {
            return Ok(());
        };
        if floating.unchanged() {
            Change::Pixels(floating.layer, floating.cut_before)
                .exchange(&mut self.document, &mut self.active);
            self.selection = floating.original_selection;
            return Ok(());
        }
        let transform = floating.transform();
        let inverse = transform.inverse();
        let paint_bounds = self.document.paint_bounds();
        let dest_bounds = transform
            .transform_rect_bbox(floating.image.rect())
            .expand()
            .intersect(paint_bounds);
        let mut before = floating.cut_before;
        let mut tile_count = self.document.tile_count();
        let mut full = false;

        if dest_bounds.area() > 0. {
            let (min, _) = TileKey::address(dest_bounds.x0 as i32, dest_bounds.y0 as i32);
            let (max, _) = TileKey::address(dest_bounds.x1 as i32 - 1, dest_bounds.y1 as i32 - 1);
            let layer = self.document.layer_mut(floating.layer);
            'tiles: for ty in min.y..=max.y {
                for tx in min.x..=max.x {
                    let key = TileKey { x: tx, y: ty };
                    let overlap = key.rect().intersect(dest_bounds);
                    if overlap.area() == 0. {
                        continue;
                    }
                    let old = layer.raster().get(&key).cloned();
                    let mut next = old.clone().unwrap_or_default();
                    let mut touched = false;
                    for y in overlap.y0 as i32..overlap.y1 as i32 {
                        let (_, start) = TileKey::address(overlap.x0 as i32, y);
                        let span = &mut next.edit()[start..start + overlap.width() as usize * 4];
                        for (i, dst) in span.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            let x = overlap.x0 as i32 + i as i32;
                            let sample = floating
                                .image
                                .sample(inverse * Point::new(x as f64 + 0.5, y as f64 + 0.5));
                            if sample[3] == 0 {
                                continue;
                            }
                            *dst = over(sample, *dst);
                            touched = true;
                        }
                    }
                    if !touched {
                        continue;
                    }
                    if old.is_none() {
                        if tile_count >= MAX_TILES {
                            full = true;
                            break 'tiles;
                        }
                        tile_count += 1;
                    }
                    before.entry(key).or_insert(old);
                    next.compact();
                    if next.is_blank() {
                        layer.raster_mut().remove(&key);
                    } else {
                        layer.raster_mut().insert(key, next);
                    }
                }
            }
        }

        if full {
            Change::Pixels(floating.layer, before).exchange(&mut self.document, &mut self.active);
            self.selection = floating.original_selection;
            return Err("Transform exceeds document memory limit");
        }
        let layer = self.document.layer_mut(floating.layer);
        before.retain(|key, prev| layer.raster().get(key) != prev.as_ref());
        layer.content_epoch += 1;
        if !before.is_empty() {
            self.history.record(
                "Transform",
                Change::Pixels(floating.layer, before),
                &self.document,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::document::{Document, Tile};

    use super::*;

    #[test]
    fn lasso_transform_keeps_pixels_outside_the_mask_and_restores_selection_on_cancel() {
        let mut s = Session::new(Document::new("Lasso".into(), 64, 64).unwrap());
        let red = [230, 40, 50, 255];
        let mut tile = Tile::default();
        for y in 10..22 {
            for x in 10..22 {
                let (_, offset) = TileKey::address(x, y);
                tile.edit()[offset..offset + 4].copy_from_slice(&red);
            }
        }
        let id = s.active();
        s.document
            .layer_mut(id)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);
        let mask = Selection::lasso(
            &[
                Point::new(10., 10.),
                Point::new(22., 10.),
                Point::new(10., 22.),
            ],
            s.document.paint_bounds(),
        )
        .unwrap();
        assert!(mask.contains(12, 12));
        assert!(!mask.contains(19, 19));
        s.selection = Some(mask.clone());
        s.begin_transform().unwrap();
        assert_eq!(s.current_layer().pixel(19, 19), Some(red));
        s.cancel_transform();
        let restored = s.selection.as_ref().unwrap();
        for y in 10..22 {
            for x in 10..22 {
                assert_eq!(restored.contains(x, y), mask.contains(x, y));
                assert_eq!(s.current_layer().pixel(x, y), Some(red));
            }
        }
        assert!(s.past().next().is_none());
        s.begin_transform().unwrap();
        s.floating_mut().unwrap().image.placement.center.x += 30.;
        s.commit_transform().unwrap();
        assert_eq!(s.current_layer().pixel(19, 19), Some(red));
        assert_eq!(s.current_layer().pixel(42, 12), Some(red));
        assert_eq!(s.current_layer().pixel(49, 19).unwrap_or_default(), [0; 4]);
    }

    #[test]
    fn selection_transform_moves_flips_commits_and_cancels_cleanly() {
        let mut s = Session::new(Document::new("Move".into(), 64, 64).unwrap());
        let id = s.active();
        let red = [230, 40, 50, 255];
        let blue = [40, 90, 230, 255];
        let mut tile = Tile::default();
        for x in 10..14 {
            let (_, off) = TileKey::address(x, 10);
            tile.edit()[off..off + 4].copy_from_slice(if x < 12 { &red } else { &blue });
        }
        s.document
            .layer_mut(id)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        s.selection = Some(Rect::new(10., 10., 14., 11.).into());
        s.begin_transform().unwrap();
        assert_eq!(s.current_layer().pixel(10, 10).unwrap_or_default(), [0; 4]);
        // Cancel restores pixels with zero undo history.
        s.cancel_transform();
        assert_eq!(s.current_layer().pixel(10, 10), Some(red));
        assert!(s.past().next().is_none());

        s.selection = Some(Rect::new(10., 10., 14., 11.).into());
        s.begin_transform().unwrap();
        s.flip_floating(true);
        s.floating_mut().unwrap().image.placement.center.x += 10.;
        s.commit_transform().unwrap();
        assert_eq!(s.current_layer().pixel(10, 10).unwrap_or_default(), [0; 4]);
        // Flipped horizontally and shifted +10: blue is now on the left, red on the right.
        assert_eq!(s.current_layer().pixel(20, 10), Some(blue));
        assert_eq!(s.current_layer().pixel(23, 10), Some(red));
        assert_eq!(s.past().next(), Some("Transform"));

        s.undo();
        assert_eq!(s.current_layer().pixel(10, 10), Some(red));
        assert_eq!(s.current_layer().pixel(20, 10).unwrap_or_default(), [0; 4]);

        // Non-uniform width stretch doubles X span while preserving Y height.
        s.selection = Some(Rect::new(10., 10., 14., 11.).into());
        s.begin_transform().unwrap();
        let floating = s.floating_mut().unwrap();
        floating.scale_x = 2.;
        floating.scale_y = 1.;
        s.commit_transform().unwrap();
        assert_eq!(s.current_layer().pixel(8, 10), Some(red));
        assert_eq!(s.current_layer().pixel(15, 10), Some(blue));
        assert_eq!(s.current_layer().pixel(11, 9).unwrap_or_default(), [0; 4]);
    }
}
