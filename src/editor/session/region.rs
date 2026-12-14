//! Resolve contiguous fills on a snapshot. Only the UI thread installs the patch.
use std::collections::VecDeque;
use std::collections::btree_map::Entry;

use xilem::kurbo::{Point, Rect};

use crate::document::{EDGE, Layer, LayerId, MAX_TILES, Scanline, Tile, TileKey};
use crate::editor::Selection;

use super::{
    Session,
    history::{Change, Patch},
    stroke::paint_pixel,
};

/// Sampling defines the boundary mask. Paint always goes to the active raster layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampling {
    Current,
    Visible,
    References,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillMode {
    #[default]
    Bucket,
    Enclose,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FillOptions {
    pub mode: FillMode,
    pub tolerance: u8,
    pub gap: u8,
    pub expand: u8,
}

pub struct FillJob {
    layer: Layer,
    visible_layers: Option<Vec<Layer>>,
    bounds: Rect,
    selection: Option<Selection>,
    enclose: Option<Selection>,
    seed: Point,
    color: [u8; 4],
    options: FillOptions,
    capacity: usize,
}

#[derive(Debug)]
pub struct FillResult {
    layer: LayerId,
    alpha_locked: bool,
    patch: Patch,
}

impl Session {
    pub fn cycle_fill_source(&mut self) {
        self.fill_sampling = match self.fill_sampling {
            Sampling::Current => Sampling::Visible,
            Sampling::Visible if self.document.layers.iter().any(|l| l.fill_reference) => {
                Sampling::References
            }
            Sampling::Visible | Sampling::References => Sampling::Current,
        };
    }

    fn fill_sources(&self) -> Result<Option<Vec<Layer>>, &'static str> {
        if self.fill_sampling == Sampling::Current {
            return Ok(None);
        }
        let references = self.fill_sampling == Sampling::References;
        let layers: Vec<_> = self
            .document
            .layers
            .iter()
            .filter(|l| l.visible && l.opacity > 0 && (!references || l.fill_reference))
            .cloned()
            .collect();
        // A missing boundary must never silently turn a small fill into a full-frame one.
        if references && layers.is_empty() {
            return Err("Show a flagged layer or change the fill source");
        }
        Ok(Some(layers))
    }

    fn bounds(&self) -> Rect {
        self.selection
            .as_ref()
            .map(|s| s.bounds)
            .unwrap_or_else(|| self.document.frame_rect())
            .intersect(self.document.paint_bounds())
    }

    pub fn prepare_fill(&self, seed: Point) -> Result<FillJob, &'static str> {
        let layer = self.current_layer();
        if !layer.is_raster() {
            return Err("Choose a raster layer for fill");
        }
        if !layer.visible {
            return Err("Show the layer to fill it");
        }
        if layer.locked {
            return Err("Unlock the layer to fill it");
        }
        if !self.bounds().contains(seed)
            || self
                .selection
                .as_ref()
                .is_some_and(|s| !s.contains(seed.x.floor() as i32, seed.y.floor() as i32))
        {
            return Err("Fill inside the frame or select a bounded region");
        }
        let mut color = self.brush.ink;
        color[3] = (self.brush.opacity as u32 * 255 / 100) as u8;
        Ok(FillJob {
            layer: layer.clone(),
            visible_layers: self.fill_sources()?,
            seed,
            bounds: self.bounds(),
            selection: self.selection.clone(),
            enclose: None,
            color,
            options: self.fill_options,
            capacity: MAX_TILES - self.document.tile_count(),
        })
    }

    pub fn prepare_enclose_fill(&self, enclose: Selection) -> Result<FillJob, &'static str> {
        let layer = self.current_layer();
        if !layer.is_raster() {
            return Err("Choose a raster layer for fill");
        }
        if !layer.visible {
            return Err("Show the layer to fill it");
        }
        if layer.locked {
            return Err("Unlock the layer to fill it");
        }
        let region = enclose.bounds.intersect(self.bounds());
        if region.area() <= 0. {
            return Err("Enclose a region inside the frame");
        }
        let mut color = self.brush.ink;
        color[3] = (self.brush.opacity as u32 * 255 / 100) as u8;
        Ok(FillJob {
            layer: layer.clone(),
            visible_layers: self.fill_sources()?,
            seed: region.center(),
            bounds: region,
            selection: self.selection.clone(),
            enclose: Some(enclose),
            color,
            options: self.fill_options,
            capacity: MAX_TILES - self.document.tile_count(),
        })
    }

    pub fn install_fill(&mut self, fill: FillResult) {
        if !fill.patch.is_empty()
            && self
                .document
                .layer(fill.layer)
                .is_some_and(|layer| !layer.locked && layer.alpha_locked == fill.alpha_locked)
        {
            self.apply("Fill", Change::Pixels(fill.layer, fill.patch))
        }
    }

    pub fn clear_pixels(&mut self) {
        let bounds = self
            .selection
            .as_ref()
            .map_or(self.document.paint_bounds(), |s| {
                s.bounds.intersect(self.document.paint_bounds())
            });
        let lasso = self.selection.as_ref().filter(|s| s.polygon().is_some());
        let layer = &self.document.layers[self.index()];
        if !layer.is_raster()
            || !layer.visible
            || layer.locked
            || layer.alpha_locked
            || self.drawing()
        {
            return;
        }
        let mut patch = Patch::new();
        for (&key, src) in layer.raster() {
            let rect = key.rect();
            let overlap = rect.intersect(bounds);
            if overlap.area() == 0. {
                continue;
            }
            if overlap == rect && lasso.is_none() {
                patch.insert(key, None);
                continue;
            }
            let mut dst = src.clone();
            for y in overlap.y0 as i32..overlap.y1 as i32 {
                let (_, start) = TileKey::address(overlap.x0 as i32, y);
                let span = &mut dst.edit()[start..start + overlap.width() as usize * 4];
                for (i, pixel) in span.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    if lasso.is_none_or(|s| s.contains(overlap.x0 as i32 + i as i32, y)) {
                        *pixel = [0; 4]
                    }
                }
            }
            dst.compact();
            if dst != *src {
                patch.insert(key, (!dst.is_blank()).then_some(dst));
            }
        }
        if !patch.is_empty() {
            self.apply("Clear", Change::Pixels(layer.id, patch))
        }
    }
}

impl FillJob {
    fn match_active_layer(&self, mask: &mut [u8], w: usize, target: [u8; 4]) {
        let (x0, y0) = (self.bounds.x0 as i32, self.bounds.y0 as i32);
        let tol = self.options.tolerance;
        mask.fill(u8::from(colors_match([0; 4], target, tol)));
        for (&key, tile) in self.layer.raster() {
            let r = key.rect().intersect(self.bounds);
            if r.area() == 0. {
                continue;
            }
            for y in r.y0 as i32..r.y1 as i32 {
                let (_, offset) = TileKey::address(r.x0 as i32, y);
                let start = (y - y0) as usize * w + (r.x0 as i32 - x0) as usize;
                for (i, m) in mask[start..start + r.width() as usize]
                    .iter_mut()
                    .enumerate()
                {
                    *m = u8::from(colors_match(tile.pixel(offset + i * 4), target, tol));
                }
            }
        }
    }

    fn build_open_mask(&self, mask: &mut [u8], w: usize) {
        let (x0, y0) = (self.bounds.x0 as i32, self.bounds.y0 as i32);
        let alpha_cutoff = self.options.tolerance.max(16);
        if let Some(layers) = &self.visible_layers {
            let mut scanline = Scanline::new(w);
            for (y, row) in mask.chunks_mut(w).enumerate() {
                let composite = scanline.render(layers, x0, y0 + y as i32, [0; 4]);
                for (cell, &pixel) in row.iter_mut().zip(composite) {
                    *cell = u8::from(pixel[3] < alpha_cutoff);
                }
            }
            return;
        }
        mask.fill(1);
        for (&key, tile) in self.layer.raster() {
            let r = key.rect().intersect(self.bounds);
            if r.area() == 0. {
                continue;
            }
            for y in r.y0 as i32..r.y1 as i32 {
                let (_, offset) = TileKey::address(r.x0 as i32, y);
                let start = (y - y0) as usize * w + (r.x0 as i32 - x0) as usize;
                for (i, m) in mask[start..start + r.width() as usize]
                    .iter_mut()
                    .enumerate()
                {
                    *m = u8::from(tile.pixel(offset + i * 4)[3] < alpha_cutoff);
                }
            }
        }
    }

    pub fn run(self) -> Result<FillResult, &'static str> {
        let (x0, y0) = (self.bounds.x0 as i32, self.bounds.y0 as i32);
        let (w, h) = (self.bounds.width() as usize, self.bounds.height() as usize);
        if w > 8192 || h > 8192 {
            return Err("Select a smaller region for fill");
        }
        let mut result = FillResult {
            layer: self.layer.id,
            alpha_locked: self.layer.alpha_locked,
            patch: Patch::new(),
        };
        if self.color[3] == 0 {
            return Ok(result);
        }

        if let Some(enclose) = &self.enclose {
            let mut open = vec![0u8; w * h];
            self.build_open_mask(&mut open, w);
            let gap = self.options.gap as usize;
            let work = if gap > 0 {
                erode_mask(&open, w, h, gap)
            } else {
                open.clone()
            };
            // Seed exterior flood from all open pixels outside the lasso or on the boundary.
            let mut exterior = vec![0u8; w * h];
            let mut queue = VecDeque::new();
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if work[i] == 0 {
                        continue;
                    }
                    let on_edge = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
                    if on_edge || !enclose.contains(x0 + x as i32, y0 + y as i32) {
                        exterior[i] = 1;
                        queue.push_back((x, y));
                    }
                }
            }
            while let Some((x, y)) = queue.pop_front() {
                for (nx, ny) in [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ] {
                    if nx < w && ny < h {
                        let ni = ny * w + nx;
                        if work[ni] != 0 && exterior[ni] == 0 {
                            exterior[ni] = 1;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }
            let mut filled = vec![0u8; w * h];
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if work[i] != 0
                        && exterior[i] == 0
                        && enclose.contains(x0 + x as i32, y0 + y as i32)
                    {
                        filled[i] = 1;
                    }
                }
            }
            if gap > 0 {
                filled = dilate_mask(&filled, w, h, gap);
                for (f, &o) in filled.iter_mut().zip(&open) {
                    *f &= o;
                }
            }
            if self.options.expand > 0 {
                filled = dilate_mask(&filled, w, h, self.options.expand as usize);
            }
            self.apply_mask(&filled, w, h, (x0, y0), None, &mut result)?;
            return Ok(result);
        }

        let (sx, sy) = (self.seed.x.floor() as i32, self.seed.y.floor() as i32);
        let active_paint = if self.visible_layers.is_none()
            && self.options.tolerance == 0
            && self.options.expand == 0
        {
            let target = self.layer.pixel(sx, sy).unwrap_or_default();
            let paint = paint_pixel(self.color, target, self.layer.alpha_locked);
            if paint == target {
                return Ok(result);
            }
            Some((target, paint))
        } else {
            None
        };

        // One byte per selected pixel, including empty tiles. The scanline queue
        // stores adjacent runs, never a recursive stack per pixel.
        let mut mask = vec![0u8; w * h];
        if let Some(layers) = &self.visible_layers {
            match_visible_layers(
                layers,
                &mut mask,
                w,
                (x0, y0),
                (sx, sy),
                self.options.tolerance,
            );
        } else {
            let target = self.layer.pixel(sx, sy).unwrap_or_default();
            self.match_active_layer(&mut mask, w, target);
        }
        if let Some(clip) = self.selection.as_ref().filter(|s| s.polygon().is_some()) {
            for (y, row) in mask.chunks_mut(w).enumerate() {
                for (x, cell) in row.iter_mut().enumerate() {
                    if !clip.contains(x0 + x as i32, y0 + y as i32) {
                        *cell = 0
                    }
                }
            }
        }
        let seed_x = (sx - x0) as usize;
        let seed_y = (sy - y0) as usize;
        let gap = self.options.gap as usize;
        let mut work = if gap > 0 {
            let eroded = erode_mask(&mask, w, h, gap);
            if eroded[seed_y * w + seed_x] != 0 {
                eroded
            } else {
                mask.clone()
            }
        } else {
            mask.clone()
        };
        let mut filled = vec![0u8; w * h];
        let mut queue = VecDeque::from([(seed_x, seed_y)]);
        while let Some((x, y)) = queue.pop_front() {
            let row = &mut work[y * w..(y + 1) * w];
            if row[x] == 0 {
                continue;
            }
            let (mut l, mut r) = (x, x + 1);
            while l > 0 && row[l - 1] != 0 {
                l -= 1
            }
            while r < w && row[r] != 0 {
                r += 1
            }
            row[l..r].fill(0);
            filled[y * w + l..y * w + r].fill(1);
            for ny in [y.wrapping_sub(1), y + 1] {
                if ny >= h {
                    continue;
                }
                let mut in_run = false;
                for i in l..r {
                    let hit = work[ny * w + i] != 0;
                    if hit && !in_run {
                        queue.push_back((i, ny))
                    }
                    in_run = hit;
                }
            }
        }
        if gap > 0 {
            filled = dilate_mask(&filled, w, h, gap);
            for (f, &m) in filled.iter_mut().zip(&mask) {
                *f &= m;
            }
        }
        if self.options.expand > 0 {
            filled = dilate_mask(&filled, w, h, self.options.expand as usize);
        }
        self.apply_mask(
            &filled,
            w,
            h,
            (x0, y0),
            active_paint.map(|(_, paint)| paint),
            &mut result,
        )?;
        Ok(result)
    }

    fn apply_mask(
        &self,
        filled: &[u8],
        w: usize,
        h: usize,
        (x0, y0): (i32, i32),
        solid_paint: Option<[u8; 4]>,
        result: &mut FillResult,
    ) -> Result<(), &'static str> {
        let mut capacity = self.capacity;
        let clip_poly = self.selection.as_ref().filter(|s| s.polygon().is_some());
        let enclose_poly = self.enclose.as_ref();
        for y in 0..h {
            let row = &filled[y * w..(y + 1) * w];
            let mut x = 0;
            while x < w {
                if row[x] == 0 {
                    x += 1;
                    continue;
                }
                let mut r = x + 1;
                while r < w && row[r] != 0 {
                    r += 1;
                }
                let mut l = x;
                while l < r {
                    let dx = x0 + l as i32;
                    let dy = y0 + y as i32;
                    let (key, start) = TileKey::address(dx, dy);
                    let n = (r - l).min(EDGE as usize - dx.rem_euclid(EDGE as i32) as usize);
                    let source = self.layer.raster().get(&key);
                    if self.layer.alpha_locked && source.is_none() {
                        l += n;
                        continue;
                    }
                    if let Entry::Vacant(slot) = result.patch.entry(key) {
                        let data = match source {
                            Some(tile) => tile.clone(),
                            None => {
                                capacity = capacity
                                    .checked_sub(1)
                                    .ok_or("Fill exceeds document memory limit")?;
                                Tile::default()
                            }
                        };
                        slot.insert(Some(data));
                    }
                    let dst = result
                        .patch
                        .get_mut(&key)
                        .and_then(Option::as_mut)
                        .expect("fill tile exists");
                    let pixels = dst.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
                    if let Some(paint) = solid_paint
                        && clip_poly.is_none()
                        && enclose_poly.is_none()
                    {
                        pixels.fill(paint);
                    } else {
                        for (i, pixel) in pixels.iter_mut().enumerate() {
                            let px = dx + i as i32;
                            if clip_poly.is_some_and(|s| !s.contains(px, dy))
                                || enclose_poly.is_some_and(|s| !s.contains(px, dy))
                            {
                                continue;
                            }
                            *pixel = paint_pixel(self.color, *pixel, self.layer.alpha_locked);
                        }
                    }
                    l += n;
                }
                x = r;
            }
        }
        result.patch.retain(|key, tile| {
            let tile = tile.as_mut().expect("fill tile exists");
            tile.compact();
            self.layer.raster().get(key) != Some(&*tile)
        });
        Ok(())
    }
}

fn colors_match(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
    let a = if a[3] == 0 { [0; 4] } else { a };
    let b = if b[3] == 0 { [0; 4] } else { b };
    if tolerance == 0 {
        return a == b;
    }
    a[0].abs_diff(b[0]) <= tolerance
        && a[1].abs_diff(b[1]) <= tolerance
        && a[2].abs_diff(b[2]) <= tolerance
        && a[3].abs_diff(b[3]) <= tolerance
}

fn erode_mask(src: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    // Treat pixels outside the bounding box as open so the frame/lasso perimeter
    // never behaves like an artificial ink wall.
    let mut horiz = vec![0u8; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out = &mut horiz[y * w..(y + 1) * w];
        let mut run = radius;
        for x in 0..w {
            run = if row[x] != 0 { run + 1 } else { 0 };
            if run > radius {
                out[x] = 1;
            }
        }
        run = radius;
        for x in (0..w).rev() {
            run = if row[x] != 0 { run + 1 } else { 0 };
            if run <= radius {
                out[x] = 0;
            }
        }
    }
    let mut out = vec![0u8; w * h];
    for x in 0..w {
        let mut run = radius;
        for y in 0..h {
            run = if horiz[y * w + x] != 0 { run + 1 } else { 0 };
            if run > radius {
                out[y * w + x] = 1;
            }
        }
        run = radius;
        for y in (0..h).rev() {
            run = if horiz[y * w + x] != 0 { run + 1 } else { 0 };
            if run <= radius {
                out[y * w + x] = 0;
            }
        }
    }
    out
}

fn dilate_mask(src: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut horiz = vec![0u8; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out = &mut horiz[y * w..(y + 1) * w];
        let mut countdown = 0usize;
        for x in 0..w {
            if row[x] != 0 {
                countdown = radius + 1;
            }
            if countdown > 0 {
                out[x] = 1;
                countdown -= 1;
            }
        }
        countdown = 0;
        for x in (0..w).rev() {
            if row[x] != 0 {
                countdown = radius + 1;
            }
            if countdown > 0 {
                out[x] = 1;
                countdown -= 1;
            }
        }
    }
    let mut out = vec![0u8; w * h];
    for x in 0..w {
        let mut countdown = 0usize;
        for y in 0..h {
            if horiz[y * w + x] != 0 {
                countdown = radius + 1;
            }
            if countdown > 0 {
                out[y * w + x] = 1;
                countdown -= 1;
            }
        }
        countdown = 0;
        for y in (0..h).rev() {
            if horiz[y * w + x] != 0 {
                countdown = radius + 1;
            }
            if countdown > 0 {
                out[y * w + x] = 1;
                countdown -= 1;
            }
        }
    }
    out
}

fn match_visible_layers(
    layers: &[Layer],
    mask: &mut [u8],
    width: usize,
    (x0, y0): (i32, i32),
    (sx, sy): (i32, i32),
    tolerance: u8,
) {
    let mut scanline = Scanline::new(width);
    // Evaluate the seed row through the same clipping-group Scanline renderer.
    let target = scanline.render(layers, x0, sy, [0; 4])[(sx - x0) as usize];
    for (y, row) in mask.chunks_mut(width).enumerate() {
        let composite = scanline.render(layers, x0, y0 + y as i32, [0; 4]);
        for (cell, &pixel) in row.iter_mut().zip(composite) {
            *cell = u8::from(colors_match(pixel, target, tolerance));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        brush::over,
        config::EditorConfig,
        document::{Blend, Document},
        editor::Tool,
    };

    use super::*;

    #[test]
    fn alpha_locked_fill_preserves_partial_alpha_and_clear_is_blocked() {
        let mut s = Session::new(Document::new("Study".into(), 256, 16).unwrap());
        let id = s.active();
        let (key, offset) = TileKey::address(2, 3);
        let original = [0, 0, 255, 91];
        let mut tile = Tile::default();
        tile.edit()[offset..offset + 4].copy_from_slice(&original);
        s.document.layer_mut(id).raster_mut().insert(key, tile);
        s.apply("Alpha lock", Change::AlphaLock(id));
        assert!(s.current_layer().alpha_locked);
        s.undo();
        assert!(!s.current_layer().alpha_locked);
        s.redo();
        assert!(s.current_layer().alpha_locked);

        s.brush.ink = [255, 0, 0, 255];
        s.brush.opacity = 50;
        let job = s.prepare_fill((2., 3.).into()).unwrap();
        s.install_fill(job.run().unwrap());
        assert_eq!(s.current_layer().pixel(2, 3), Some([127, 0, 128, 91]));
        let job = s.prepare_fill((3., 3.).into()).unwrap();
        assert!(job.run().unwrap().patch.is_empty());
        s.fill_sampling = Sampling::Visible;
        let job = s.prepare_fill((200., 3.).into()).unwrap();
        assert!(job.run().unwrap().patch.is_empty());
        s.clear_pixels();
        assert_eq!(s.current_layer().pixel(2, 3), Some([127, 0, 128, 91]));
        s.undo();
        assert_eq!(s.current_layer().pixel(2, 3), Some(original));
    }

    #[test]
    fn references_bound_the_fill_without_sampling_unmarked_artwork() {
        let mut s = Session::new(Document::new("Study".into(), 32, 18).unwrap());
        let destination = s.active();
        s.brush.diameter = 2;
        s.brush.opacity = 100;
        for x in [6., 16., 26.] {
            s.create_layer(true, Blend::Normal).unwrap();
            s.add_path(vec![(x, 0.).into(), (x, 18.).into()]).unwrap();
            if x != 16. {
                s.toggle_fill_reference();
                s.toggle_lock();
            }
        }
        s.select(destination);
        s.cycle_fill_source();
        s.cycle_fill_source();
        assert_eq!(s.fill_sampling, Sampling::References);
        let color = [190, 70, 120, 255];
        s.brush.ink = color;
        let job = s.prepare_fill((10., 9.).into()).unwrap();
        s.install_fill(job.run().unwrap());
        assert_eq!(s.current_layer().pixel(20, 9), Some(color));
        for x in [2, 29] {
            assert_eq!(s.current_layer().pixel(x, 9), Some([0; 4]));
        }
        s.undo();
        assert_eq!(s.current_layer().tile_count(), 0);
    }

    #[test]
    fn missing_references_cannot_flood_the_frame() {
        let mut s = Session::new(Document::new("Study".into(), 32, 18).unwrap());
        let reference = s.active();
        s.toggle_fill_reference();
        s.undo();
        assert!(!s.current_layer().fill_reference);
        s.redo();
        assert!(s.current_layer().fill_reference);
        s.duplicate().unwrap();
        assert!(!s.current_layer().fill_reference);
        s.fill_sampling = Sampling::References;
        let seed = Point::new(3., 3.);
        s.toggle(reference);
        assert!(s.prepare_fill(seed).is_err());
        s.toggle(reference);
        s.document.layer_mut(reference).opacity = 0;
        assert!(s.prepare_fill(seed).is_err());
        s.document.layer_mut(reference).fill_reference = false;
        assert!(s.prepare_fill(seed).is_err());
        s.cycle_fill_source();
        assert_eq!(s.fill_sampling, Sampling::Current);
    }

    #[test]
    fn visible_fill_snapshots_an_opaque_white_vector_boundary() {
        let mut s = Session::new(Document::new("Study".into(), 32, 18).unwrap());
        let destination = s.active();
        s.create_layer(true, Blend::Normal).unwrap();
        let boundary = s.active();
        s.brush.ink = [255; 4];
        s.brush.diameter = 3;
        s.add_path(vec![(16.5, 0.).into(), (16.5, 18.).into()])
            .unwrap();
        s.select(destination);
        s.fill_sampling = Sampling::Visible;
        let ink = [80, 110, 140, 255];
        s.brush.ink = ink;
        s.brush.opacity = 100;
        let job = s.prepare_fill((5., 9.).into()).unwrap();
        s.toggle(boundary);
        s.install_fill(job.run().unwrap());
        assert_eq!(s.current_layer().pixel(5, 9), Some(ink));
        assert_eq!(s.current_layer().pixel(16, 9), Some([0; 4]));
        assert_eq!(s.current_layer().pixel(25, 9), Some([0; 4]));
        s.undo();
        assert_eq!(s.current_layer().pixel(5, 9), None);
    }

    #[test]
    fn visible_fill_blends_over_each_destination_pixel() {
        let mut s = Session::new(Document::new("Study".into(), 10, 10).unwrap());
        let destination = s.active();
        let (key, offset) = TileKey::address(2, 3);
        let original = [25, 50, 75, 255];
        let mut tile = Tile::default();
        tile.edit()[offset..offset + 4].copy_from_slice(&original);
        s.document
            .layer_mut(destination)
            .raster_mut()
            .insert(key, tile);
        s.add_layer().unwrap();
        s.document
            .layer_mut(s.active())
            .raster_mut()
            .insert(key, Tile::Solid([70, 90, 110, 255]));
        s.select(destination);
        s.fill_sampling = Sampling::Visible;
        s.brush.ink = [240, 50, 25, 255];
        s.brush.opacity = 50;
        let paint = [240, 50, 25, 127];
        let fill = s.prepare_fill((1., 3.).into()).unwrap().run().unwrap();
        s.install_fill(fill);
        assert_eq!(s.current_layer().pixel(1, 3), Some(paint));
        assert_eq!(s.current_layer().pixel(2, 3), Some(over(paint, original)));
        s.document.layer_mut(destination).locked = true;
        assert!(s.prepare_fill((1., 3.).into()).is_err());
    }

    #[test]
    fn selection_clips_lines_flood_and_clear_across_tiles() {
        let mut s = Session::new(Document::new("Study".into(), 300, 180).unwrap());
        s.configure(EditorConfig::parse("history_steps=5\nhistory_mib=8").unwrap());
        s.selection = Some(Rect::new(70., 50., 260., 151.).into());
        s.tool = Tool::Line;
        s.brush.diameter = 4;
        s.begin((170., 0.).into()).unwrap();
        s.extend((170., 179.).into()).unwrap();
        s.finish();
        assert_eq!(s.past().next(), Some("Line"));
        let black = s.brush.ink;
        let red = [230, 40, 55, 255];
        s.brush.ink = red;
        assert!(s.prepare_fill((69., 119.).into()).is_err());
        let fill = s.prepare_fill((92., 94.).into()).unwrap().run().unwrap();
        assert_eq!(s.document.sample(92, 94), [255; 4]);
        s.install_fill(fill);
        for (x, y, want) in [
            (70, 50, red),
            (164, 150, red),
            (170, 150, black),
            (170, 151, [255; 4]),
            (180, 116, [255; 4]),
            (69, 110, [255; 4]),
        ] {
            assert_eq!(s.document.sample(x, y), want);
        }
        s.selection = Some(Rect::new(90., 114., 180., 145.).into());
        s.clear_pixels();
        assert_eq!(s.document.sample(129, 130), [255; 4]);
        assert_eq!(s.document.sample(89, 130), red);
        s.undo();
        assert_eq!(s.document.sample(129, 130), red);
        s.undo();
        assert_eq!(s.document.sample(129, 130), [255; 4]);
        assert_eq!(s.document.sample(170, 130), black);
        s.undo();
        assert_eq!(s.document.tile_count(), 0);
        assert_eq!(s.future().collect::<Vec<_>>(), ["Line", "Fill", "Clear"]);
    }

    #[test]
    fn sparse_duplicate_remains_independent_and_undoable() {
        let mut s = Session::new(Document::new("Study".into(), 8192, 8192).unwrap());
        s.configure(EditorConfig::parse("history_steps=5\nhistory_mib=8").unwrap());
        assert_eq!(s.document.tile_count(), 0);
        s.begin((88., 88.).into()).unwrap();
        s.finish();
        let source = s.active();
        s.duplicate().unwrap();
        let copy = s.active();
        s.rename("Inks").unwrap();
        s.clear_pixels();
        s.toggle(source);
        assert_eq!(s.document.sample(88, 88), [255; 4]);
        s.undo();
        assert_eq!(s.document.sample(88, 88), s.brush.ink);
        s.undo();
        assert_eq!(s.document.layer(copy).unwrap().name, "Inks");
        s.undo();
        s.undo();
        assert_eq!(s.active(), source);
        assert!(s.document.layer(copy).is_none());
        s.redo();
        assert_eq!(s.active(), copy);
    }

    #[test]
    fn smart_fill_closes_gaps_expands_under_ink_and_encloses_pockets() {
        let mut s = Session::new(Document::new("Flat".into(), 64, 64).unwrap());
        let id = s.active();
        let black = [20, 20, 20, 255];
        let mut tile = Tile::default();
        // Draw a 20x20 hollow box from (20,20) to (40,40) with a 2 px gap on the right wall.
        for x in 20..=40 {
            for y in [20, 40] {
                let (_, off) = TileKey::address(x, y);
                tile.edit()[off..off + 4].copy_from_slice(&black);
            }
        }
        for y in 20..=40 {
            for x in [20, 40] {
                if x == 40 && (29..=30).contains(&y) {
                    continue;
                }
                let (_, off) = TileKey::address(x, y);
                tile.edit()[off..off + 4].copy_from_slice(&black);
            }
        }
        s.document
            .layer_mut(id)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        let fill_color = [100, 180, 240, 255];
        s.brush.ink = fill_color;
        s.fill_options.gap = 2;
        s.fill_options.expand = 1;
        let job = s.prepare_fill((30., 30.).into()).unwrap();
        s.install_fill(job.run().unwrap());
        // Interior filled, exterior did not leak through the 2 px gap, and 1 px expanded into wall.
        assert_eq!(s.current_layer().pixel(30, 30), Some(fill_color));
        assert_eq!(s.current_layer().pixel(5, 5), Some([0; 4]));
        assert_eq!(s.current_layer().pixel(20, 25), Some(fill_color));
        s.undo();

        // Enclose & Fill: circle around the box and fill the interior pocket in one gesture.
        let lasso = Selection::lasso(
            &[
                Point::new(10., 10.),
                Point::new(50., 10.),
                Point::new(50., 50.),
                Point::new(10., 50.),
            ],
            Rect::new(0., 0., 64., 64.),
        )
        .unwrap();
        let job = s.prepare_enclose_fill(lasso).unwrap();
        s.install_fill(job.run().unwrap());
        assert_eq!(s.current_layer().pixel(30, 30), Some(fill_color));
        assert_eq!(s.current_layer().pixel(15, 15), Some([0; 4]));
    }
}
