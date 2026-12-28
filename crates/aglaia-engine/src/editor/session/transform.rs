//! Lift a raster selection (or whole raster layer) into a live free-transform
//! overlay, sharing the exact transform box and bilinear sampler as placed images.

use std::{sync::Arc, time::Duration};

use xilem::{
    kurbo::{Affine, Point, Rect, Vec2},
    peniko::{Blob, ImageAlphaType, ImageData, ImageFormat},
};

use crate::{
    brush::over,
    document::{Document, LayerId, MAX_TILES, PlacedImage, Placement, TileKey, image::rgba_len},
    editor::Selection,
};

use super::{
    Session,
    draft::{ActiveDraft, DraftHistory, DraftMode, DraftStep},
    history::{Change, History, Patch},
    prefs::ToolPrefs,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransformMode {
    /// Free drag-move of lifted pixels with only the selection outline (no cage).
    Move,
    /// Full 8-handle scale, stretch, rotate and flip bounding box (`Ctrl+T`).
    #[default]
    Transform,
}

#[derive(Clone, Copy, PartialEq)]
struct TransformState {
    placement: Placement,
    scale_x: f64,
    scale_y: f64,
    flip_x: bool,
    flip_y: bool,
}

impl DraftStep<TransformState> for TransformState {
    fn exchange(&mut self, target: &mut TransformState) {
        std::mem::swap(self, target);
    }
}

pub struct FloatingSelection {
    pub layer: LayerId,
    pub mode: TransformMode,
    pub image: PlacedImage,
    pub scale_x: f64,
    pub scale_y: f64,
    pub flip_x: bool,
    pub flip_y: bool,
    original: Placement,
    original_selection: Option<Selection>,
    cut_before: Patch,
    history: DraftHistory<TransformState>,
}

impl FloatingSelection {
    fn state(&self) -> TransformState {
        TransformState {
            placement: self.image.placement,
            scale_x: self.scale_x,
            scale_y: self.scale_y,
            flip_x: self.flip_x,
            flip_y: self.flip_y,
        }
    }

    fn apply_state(&mut self, state: TransformState) {
        self.image.placement = state.placement;
        self.scale_x = state.scale_x;
        self.scale_y = state.scale_y;
        self.flip_x = state.flip_x;
        self.flip_y = state.flip_y;
    }

    fn record_step(&mut self, previous: TransformState, merge: Option<(u8, Duration)>) {
        if self.state() == previous {
            return;
        }
        match merge {
            Some((key, window)) => self.history.record_merged(previous, key, window),
            None => self.history.record(previous),
        }
    }
    pub fn original_selection(&self) -> Option<&Selection> {
        self.original_selection.as_ref()
    }

    pub fn offset(&self) -> Vec2 {
        self.image.placement.center - self.original.center
    }

    /// True when `at` (document space) falls inside the moved selection shape
    /// (polygon-accurate for lasso selections) or lifted pixels.
    pub fn contains(&self, at: Point) -> bool {
        if let Some(selection) = &self.original_selection {
            let local = self
                .mask_transform(self.image.placement, self.scale_x, self.scale_y)
                .inverse()
                * at;
            selection.contains(local.x.floor() as i32, local.y.floor() as i32)
        } else {
            let local = self.transform().inverse() * at;
            self.image.rect().contains(local)
        }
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

    /// Exact integer top-left destination pixel when the transform is a pure
    /// translation (with optional horizontal/vertical flip) and no scaling or
    /// rotation. Snapping pure moves to whole pixels keeps line art bit-exact.
    pub fn integer_origin(&self) -> Option<(i32, i32)> {
        if self.image.placement.angle.abs() >= 1e-6
            || (self.scale_x - 1.).abs() >= 1e-6
            || (self.scale_y - 1.).abs() >= 1e-6
        {
            return None;
        }
        let origin = self.image.placement.center - self.image.rect().center().to_vec2();
        Some((origin.x.round() as i32, origin.y.round() as i32))
    }
}

impl DraftMode for FloatingSelection {
    fn is_modified(&self) -> bool {
        !self.unchanged()
    }

    fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    fn undo(&mut self, _doc: &mut Document) -> bool {
        let mut current = self.state();
        if !self.history.undo(&mut current) {
            return false;
        }
        self.apply_state(current);
        true
    }

    fn redo(&mut self, _doc: &mut Document) -> bool {
        let mut current = self.state();
        if !self.history.redo(&mut current) {
            return false;
        }
        self.apply_state(current);
        true
    }

    fn reset(&mut self, _doc: &mut Document) {
        let previous = self.state();
        self.image.placement = self.original;
        self.scale_x = 1.;
        self.scale_y = 1.;
        self.flip_x = false;
        self.flip_y = false;
        self.record_step(previous, None);
    }

    fn sync_prefs(&self, _prefs: &mut ToolPrefs) {}

    fn cancel(self, doc: &mut Document, active: &mut LayerId, selection: &mut Option<Selection>) {
        Change::Pixels(self.layer, self.cut_before).exchange(doc, active);
        *selection = self.original_selection;
    }

    fn commit(
        self,
        doc: &mut Document,
        active: &mut LayerId,
        history: &mut History,
        selection: &mut Option<Selection>,
    ) -> Result<(), &'static str> {
        if self.unchanged() {
            Change::Pixels(self.layer, self.cut_before).exchange(doc, active);
            *selection = self.original_selection;
            return Ok(());
        }
        let paint_bounds = doc.paint_bounds();
        let integer_origin = self.integer_origin();
        let transform = self.transform();
        let inverse = transform.inverse();
        let filter_x = (1. / self.scale_x.abs()).clamp(1., 16.);
        let filter_y = (1. / self.scale_y.abs()).clamp(1., 16.);
        let dest_bounds = if let Some((ox, oy)) = integer_origin {
            Rect::new(
                f64::from(ox),
                f64::from(oy),
                f64::from(ox) + f64::from(self.image.data.width),
                f64::from(oy) + f64::from(self.image.data.height),
            )
            .intersect(paint_bounds)
        } else {
            transform
                .transform_rect_bbox(self.image.rect())
                .expand()
                .intersect(paint_bounds)
        };
        let mut before = self.cut_before;
        let mut tile_count = doc.tile_count();
        let mut full = false;

        if dest_bounds.area() > 0. {
            let (min, _) = TileKey::address(dest_bounds.x0 as i32, dest_bounds.y0 as i32);
            let (max, _) = TileKey::address(dest_bounds.x1 as i32 - 1, dest_bounds.y1 as i32 - 1);
            let layer = doc.layer_mut(self.layer);
            let src_bytes = self.image.data.data.as_ref();
            let src_w = self.image.data.width as i32;
            let src_h = self.image.data.height as i32;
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
                        if let Some((ox, oy)) = integer_origin {
                            let local_y = y - oy;
                            let sy = if self.flip_y {
                                src_h - 1 - local_y
                            } else {
                                local_y
                            };
                            let row_start = sy as usize * src_w as usize * 4;
                            for (i, dst) in span.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                                let local_x = overlap.x0 as i32 + i as i32 - ox;
                                let sx = if self.flip_x {
                                    src_w - 1 - local_x
                                } else {
                                    local_x
                                };
                                let idx = row_start + sx as usize * 4;
                                let sample = [
                                    src_bytes[idx],
                                    src_bytes[idx + 1],
                                    src_bytes[idx + 2],
                                    src_bytes[idx + 3],
                                ];
                                if sample[3] == 0 {
                                    continue;
                                }
                                *dst = over(sample, *dst);
                                touched = true;
                            }
                        } else {
                            for (i, dst) in span.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                                let x = overlap.x0 as i32 + i as i32;
                                let sample = sample_bicubic(
                                    &self.image.data,
                                    inverse * Point::new(x as f64 + 0.5, y as f64 + 0.5),
                                    filter_x,
                                    filter_y,
                                );
                                if sample[3] == 0 {
                                    continue;
                                }
                                *dst = over(sample, *dst);
                                touched = true;
                            }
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
            Change::Pixels(self.layer, before).exchange(doc, active);
            *selection = self.original_selection;
            return Err("Transform exceeds document memory limit");
        }
        let layer = doc.layer_mut(self.layer);
        before.retain(|key, prev| layer.raster().get(key) != prev.as_ref());
        layer.content_epoch += 1;
        if !before.is_empty() {
            history.record("Transform", Change::Pixels(self.layer, before), doc);
        }
        Ok(())
    }
}

impl Session {
    pub fn floating(&self) -> Option<&FloatingSelection> {
        match &self.draft {
            Some(ActiveDraft::Transform(floating)) => Some(floating),
            _ => None,
        }
    }

    pub fn floating_mut(&mut self) -> Option<&mut FloatingSelection> {
        match &mut self.draft {
            Some(ActiveDraft::Transform(floating)) => Some(floating),
            _ => None,
        }
    }

    /// Lift painted pixels inside the active selection (or the entire active
    /// raster layer) for free drag-move without showing a transform cage.
    pub fn begin_move(&mut self) -> Result<(), &'static str> {
        if self.floating().is_some() {
            return Ok(());
        }
        self.begin_floating(TransformMode::Move)
    }

    /// Lift painted pixels inside the active selection (or the entire active
    /// raster layer when no selection exists) into a live 8-handle transform box.
    /// Upgrades an active Move draft to Transform in-place without resampling.
    pub fn begin_transform(&mut self) -> Result<(), &'static str> {
        if let Some(floating) = self.floating_mut() {
            floating.mode = TransformMode::Transform;
            return Ok(());
        }
        self.begin_floating(TransformMode::Transform)
    }

    fn begin_floating(&mut self, mode: TransformMode) -> Result<(), &'static str> {
        if self.draft.is_some() {
            self.commit_drafts()?;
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
        self.draft = Some(ActiveDraft::Transform(FloatingSelection {
            layer: layer_id,
            mode,
            image,
            scale_x: 1.,
            scale_y: 1.,
            flip_x: false,
            flip_y: false,
            original: placement,
            original_selection,
            cut_before,
            history: DraftHistory::default(),
        }));
        Ok(())
    }

    pub fn apply_floating_drag(&mut self, placement: Placement, scale_x: f64, scale_y: f64) {
        if let Some(ActiveDraft::Transform(floating)) = &mut self.draft {
            let previous = floating.state();
            floating.image.placement = placement;
            floating.scale_x = scale_x;
            floating.scale_y = scale_y;
            floating.record_step(previous, None);
        }
    }

    pub fn flip_floating(&mut self, horizontal: bool) {
        if let Some(ActiveDraft::Transform(floating)) = &mut self.draft {
            let previous = floating.state();
            if horizontal {
                floating.flip_x = !floating.flip_x;
            } else {
                floating.flip_y = !floating.flip_y;
            }
            floating.record_step(previous, None);
        }
    }

    pub fn nudge_floating(&mut self, delta: Vec2) {
        let merge = self.history.merge_window();
        if let Some(ActiveDraft::Transform(floating)) = &mut self.draft {
            let previous = floating.state();
            floating.image.placement.center += delta;
            floating.record_step(previous, Some((1, merge)));
        }
    }

    pub fn reset_floating(&mut self) {
        let Some(ActiveDraft::Transform(mut floating)) = self.draft.take() else {
            return;
        };
        floating.reset(&mut self.document);
        self.draft = Some(ActiveDraft::Transform(floating));
    }

    pub fn cancel_transform(&mut self) {
        if !matches!(self.draft, Some(ActiveDraft::Transform(_))) {
            return;
        }
        self.cancel_drafts();
    }

    pub fn commit_transform(&mut self) -> Result<(), &'static str> {
        if !matches!(self.draft, Some(ActiveDraft::Transform(_))) {
            return Ok(());
        }
        self.commit_drafts()
    }
}

fn catmull_rom(t: f64) -> f64 {
    let x = t.abs();
    if x < 1. {
        (1.5 * x - 2.5) * x * x + 1.
    } else if x < 2. {
        ((-0.5 * x + 2.5) * x - 4.) * x + 2.
    } else {
        0.
    }
}

/// Premultiplied Catmull-Rom resampler with area-scaled support for downscaling
/// so rotated or resized line art keeps crisp peak opacity and edge detail.
fn sample_bicubic(image: &ImageData, point: Point, filter_x: f64, filter_y: f64) -> [u8; 4] {
    let w = image.width as i32;
    let h = image.height as i32;
    if point.x < 0. || point.x >= f64::from(w) || point.y < 0. || point.y >= f64::from(h) {
        return [0; 4];
    }

    let rx = 2. * filter_x;
    let ry = 2. * filter_y;
    let cx = point.x - 0.5;
    let cy = point.y - 0.5;
    let x0 = (cx - rx).floor() as i32;
    let x1 = (cx + rx).ceil() as i32;
    let y0 = (cy - ry).floor() as i32;
    let y1 = (cy + ry).ceil() as i32;

    let bytes = image.data.as_ref();
    let stride = image.width as usize * 4;
    let inv_fx = 1. / filter_x;
    let inv_fy = 1. / filter_y;

    let mut total_w = 0.;
    let mut alpha = 0.;
    let mut rgb = [0.; 3];

    for sy in y0..=y1 {
        let wy = catmull_rom((f64::from(sy) - cy) * inv_fy);
        if wy == 0. {
            continue;
        }
        let clamped_y = sy.clamp(0, h - 1) as usize;
        let row = clamped_y * stride;
        for sx in x0..=x1 {
            let wx = catmull_rom((f64::from(sx) - cx) * inv_fx);
            if wx == 0. {
                continue;
            }
            let w_tap = wx * wy;
            total_w += w_tap;
            let clamped_x = sx.clamp(0, w - 1) as usize;
            let idx = row + clamped_x * 4;
            let a = f64::from(bytes[idx + 3]);
            if a == 0. {
                continue;
            }
            let wa = w_tap * a;
            alpha += wa;
            rgb[0] += wa * f64::from(bytes[idx]);
            rgb[1] += wa * f64::from(bytes[idx + 1]);
            rgb[2] += wa * f64::from(bytes[idx + 2]);
        }
    }

    if total_w.abs() < 1e-9 {
        return [0; 4];
    }
    let a_out = (alpha / total_w).clamp(0., 255.);
    if a_out < 0.5 {
        return [0; 4];
    }
    let max_premul = a_out * 255.;
    let inv_a = 1. / a_out;
    let [r, g, b] = rgb.map(|c| {
        let premul = (c / total_w).clamp(0., max_premul);
        (premul * inv_a).round().clamp(0., 255.) as u8
    });
    [r, g, b, a_out.round() as u8]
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

    #[test]
    fn pure_move_with_fractional_offset_preserves_exact_line_art_pixels() {
        let mut s = Session::new(Document::new("CrispLine".into(), 64, 64).unwrap());
        let id = s.active();
        let ink = [12, 16, 22, 255];
        let mut tile = Tile::default();
        for x in 10..26 {
            let (_, off) = TileKey::address(x, 20);
            tile.edit()[off..off + 4].copy_from_slice(&ink);
        }
        s.document
            .layer_mut(id)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        s.selection = Some(Rect::new(10., 20., 26., 21.).into());
        s.begin_transform().unwrap();
        // Fractional drag delta must snap cleanly to whole pixels with zero blur.
        s.floating_mut().unwrap().image.placement.center += Vec2::new(11.43, -4.57);
        s.commit_transform().unwrap();

        for x in 21..37 {
            assert_eq!(s.current_layer().pixel(x, 15), Some(ink));
            assert_eq!(s.current_layer().pixel(x, 14).unwrap_or_default()[3], 0);
            assert_eq!(s.current_layer().pixel(x, 16).unwrap_or_default()[3], 0);
        }
    }

    #[test]
    fn rotated_and_downscaled_line_preserves_peak_opacity() {
        let mut s = Session::new(Document::new("ScaleLine".into(), 96, 96).unwrap());
        let id = s.active();
        let ink = [10, 12, 18, 255];
        let mut tile = Tile::default();
        for y in 20..23 {
            for x in 16..64 {
                let (_, off) = TileKey::address(x, y);
                tile.edit()[off..off + 4].copy_from_slice(&ink);
            }
        }
        s.document
            .layer_mut(id)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        s.selection = Some(Rect::new(16., 20., 64., 23.).into());
        s.begin_transform().unwrap();
        let floating = s.floating_mut().unwrap();
        floating.image.placement.angle = 0.3;
        floating.scale_x = 0.5;
        floating.scale_y = 0.5;
        s.commit_transform().unwrap();

        let max_alpha = (0..96)
            .flat_map(|y| (0..96).map(move |x| (x, y)))
            .filter_map(|(x, y)| s.current_layer().pixel(x, y).map(|p| p[3]))
            .max()
            .unwrap_or(0);
        assert!(
            max_alpha >= 200,
            "downscaled rotated line lost too much opacity: {max_alpha}"
        );
    }

    #[test]
    fn transform_edits_and_reset_undo_redo_without_exiting_mode() {
        let mut s = Session::new(Document::new("TransformUndo".into(), 64, 64).unwrap());
        let id = s.active();
        let mut tile = Tile::default();
        let (_, off) = TileKey::address(20, 20);
        tile.edit()[off..off + 4].copy_from_slice(&[200, 40, 40, 255]);
        s.document
            .layer_mut(id)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        s.begin_transform().unwrap();
        let start = s.floating().unwrap().image.placement;
        let moved = Placement {
            center: start.center + Vec2::new(12., 0.),
            ..start
        };
        s.apply_floating_drag(moved, 1., 1.);
        s.flip_floating(true);
        assert!(s.floating().unwrap().flip_x);

        // Undo reverts flip while keeping drag move and staying in Transform.
        s.undo();
        assert!(s.floating().is_some());
        assert!(!s.floating().unwrap().flip_x);
        assert_eq!(s.floating().unwrap().image.placement, moved);

        // Redo restores flip.
        s.redo();
        assert!(s.floating().unwrap().flip_x);

        // Reset restores origin AND can be undone back to the moved+flipped state.
        s.reset_floating();
        assert!(s.floating().unwrap().unchanged());
        s.undo();
        assert!(s.floating().unwrap().flip_x);
        assert_eq!(s.floating().unwrap().image.placement, moved);

        // Undoing back to start stays in Transform even on extra Ctrl+Z presses.
        s.undo();
        s.undo();
        assert!(s.floating().unwrap().unchanged());
        assert!(!s.can_undo());
        s.undo();
        assert!(s.floating().is_some());
    }
}
