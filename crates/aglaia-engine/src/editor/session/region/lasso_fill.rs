//! Direct freehand Lasso Fill, Directional Gradient & Cut: anti-aliased
//! 4-subscanline polygon coverage scan-converted straight into the active
//! raster layer, respecting active selection masks and alpha lock in one
//! atomic undo step.

use std::collections::btree_map::Entry;

use xilem::kurbo::{Point, Rect, Vec2};

use crate::document::{EDGE, MAX_TILES, Tile, TileKey};

use super::super::{
    Session,
    history::{Change, Patch},
    stroke::{mix_rgb, paint_pixel},
};

const MAX_LASSO_FILL_DIM: f64 = 8192.;
const MAX_LASSO_CROSSINGS: usize = 4_194_304;
const SUB_SAMPLES: [f64; 4] = [0.125, 0.375, 0.625, 0.875];
const SUB_WEIGHT: f64 = 255. / 4.;

/// Operation performed when releasing a Lasso Fill gesture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LassoFillMode {
    /// Solid fill using active primary ink and brush opacity.
    #[default]
    Paint,
    /// Directional gradient from stroke start (primary) to farthest tip (secondary).
    Gradient,
    /// Carve pixels out of the active raster layer.
    Cut,
}

impl LassoFillMode {
    pub fn next(self) -> Self {
        match self {
            Self::Paint => Self::Gradient,
            Self::Gradient => Self::Cut,
            Self::Cut => Self::Paint,
        }
    }

    pub fn history_label(self) -> &'static str {
        match self {
            Self::Paint => "Lasso fill",
            Self::Gradient => "Lasso gradient",
            Self::Cut => "Lasso cut",
        }
    }
}

/// Linear gradient span anchored at where the artist pressed (root) and pointed
/// toward the farthest traced vertex (tip), so looping back to close a hair
/// lock or shadow silhouette always preserves the natural root-to-tip axis.
#[derive(Clone, Copy)]
struct GradientAxis {
    origin: Point,
    delta: Vec2,
    inv_len2: f64,
}

impl GradientAxis {
    fn from_points(points: &[Point]) -> Option<Self> {
        let origin = *points.first()?;
        let mut far = origin;
        let mut best_d2 = 0.;
        for &p in &points[1..] {
            let d2 = (p - origin).hypot2();
            if d2 > best_d2 {
                best_d2 = d2;
                far = p;
            }
        }
        if best_d2 < 1e-6 {
            return None;
        }
        Some(Self {
            origin,
            delta: far - origin,
            inv_len2: best_d2.recip(),
        })
    }

    fn mix_at(self, x: i32, y: i32) -> u8 {
        let p = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
        let t = ((p - self.origin).dot(self.delta) * self.inv_len2).clamp(0., 1.);
        let eased = t * t * (3. - 2. * t);
        (eased * 255.).round() as u8
    }
}

fn cut_pixel(dst: [u8; 4], cut_alpha: u8) -> [u8; 4] {
    if dst[3] == 0 || cut_alpha == 0 {
        return dst;
    }
    let keep = 255 - u32::from(cut_alpha);
    let next_alpha = ((u32::from(dst[3]) * keep + 127) / 255) as u8;
    if next_alpha == 0 {
        [0; 4]
    } else {
        [dst[0], dst[1], dst[2], next_alpha]
    }
}

struct RowScratch {
    crossings: Vec<f64>,
    accum: Vec<f64>,
    cov: Vec<u8>,
    budget: usize,
}

impl RowScratch {
    fn new(width: usize) -> Self {
        Self {
            crossings: Vec::with_capacity(32),
            accum: vec![0.0; width],
            cov: vec![0u8; width],
            budget: MAX_LASSO_CROSSINGS,
        }
    }

    /// Evaluate 4 stratified horizontal sub-scanlines for integer row `y`,
    /// accumulating anti-aliased coverage (`0..=255`) into `self.cov[0..w]`.
    fn rasterize_row(
        &mut self,
        edges: &[(Point, Point)],
        y: i32,
        x0: i32,
    ) -> Result<bool, &'static str> {
        let w = self.accum.len();
        self.accum.fill(0.);
        let y_base = f64::from(y);
        let mut any_hit = false;

        for &sub in &SUB_SAMPLES {
            let sy = y_base + sub;
            self.crossings.clear();
            for &(a, b) in edges {
                if a.y <= sy && b.y > sy {
                    self.budget = self
                        .budget
                        .checked_sub(1)
                        .ok_or("Lasso shape is too complex")?;
                    let t = (sy - a.y) / (b.y - a.y);
                    self.crossings.push(a.x + (b.x - a.x) * t);
                }
            }
            if self.crossings.len() < 2 {
                continue;
            }
            self.crossings.sort_unstable_by(f64::total_cmp);
            for &[left, right] in self.crossings.as_chunks::<2>().0 {
                if right <= left {
                    continue;
                }
                let min_x = (left.floor() as i32).max(x0);
                let max_x = (right.ceil() as i32).min(x0 + w as i32);
                if min_x >= max_x {
                    continue;
                }
                any_hit = true;
                for px in min_x..max_x {
                    let lo = left.max(f64::from(px));
                    let hi = right.min(f64::from(px + 1));
                    let frac = (hi - lo).clamp(0., 1.);
                    self.accum[(px - x0) as usize] += frac * SUB_WEIGHT;
                }
            }
        }

        if any_hit {
            for (dst, &val) in self.cov.iter_mut().zip(self.accum.iter()) {
                *dst = val.round().clamp(0., 255.) as u8;
            }
        }
        Ok(any_hit)
    }
}

impl Session {
    /// Validate that the active layer can accept a Lasso Fill gesture before drag begins.
    pub fn validate_lasso_fill(&self, mode: LassoFillMode) -> Result<(), &'static str> {
        if self.has_draft() {
            return Err("Apply or cancel the active adjustment first");
        }
        let layer = self.current_layer();
        if !layer.is_raster() {
            return Err("Choose a raster layer for lasso fill");
        }
        if !self.document.is_layer_visible(layer) {
            return Err("Show the layer before filling");
        }
        if self.document.is_layer_locked(layer) {
            return Err("Unlock the layer before filling");
        }
        if mode == LassoFillMode::Cut && layer.alpha_locked {
            return Err("Unlock transparency before cutting");
        }
        Ok(())
    }

    /// Scan-convert a closed freehand polygon straight into the active raster
    /// layer with 4× subpixel anti-aliasing, respecting selection and alpha lock.
    pub fn commit_lasso_fill(
        &mut self,
        points: &[Point],
        mode: LassoFillMode,
    ) -> Result<(), &'static str> {
        self.validate_lasso_fill(mode)?;
        if points.len() < 3 {
            return Ok(());
        }
        let ink_alpha = (u32::from(self.brush.opacity) * 255 / 100) as u8;
        if ink_alpha == 0 {
            return Ok(());
        }

        let mut poly_bounds = Rect::from_points(points[0], points[0]);
        for &p in &points[1..] {
            poly_bounds = poly_bounds.union_pt(p);
        }
        let clip_bounds = self
            .selection
            .as_ref()
            .map_or_else(|| self.document.paint_bounds(), |s| s.bounds)
            .intersect(self.document.paint_bounds());
        let region = poly_bounds.expand().intersect(clip_bounds);
        if region.area() <= 0. {
            return Ok(());
        }
        if region.width() > MAX_LASSO_FILL_DIM || region.height() > MAX_LASSO_FILL_DIM {
            return Err("Draw a smaller lasso fill region");
        }

        // Pre-orient non-horizontal edges with `a.y < b.y` and skip edges outside `region`.
        let mut edges = Vec::with_capacity(points.len());
        for (&p0, &p1) in points.iter().zip(points.iter().cycle().skip(1)) {
            if (p0.y - p1.y).abs() < 1e-9 {
                continue;
            }
            let (a, b) = if p0.y < p1.y { (p0, p1) } else { (p1, p0) };
            if b.y < region.y0 || a.y > region.y1 {
                continue;
            }
            edges.push((a, b));
        }
        if edges.len() < 2 {
            return Ok(());
        }

        let x0 = region.x0 as i32;
        let y0 = region.y0 as i32;
        let w = region.width() as usize;
        let h = region.height() as usize;
        let layer_id = self.active();
        let layer = self.current_layer();
        let alpha_locked = layer.alpha_locked;
        let primary = self.brush.ink;
        let secondary = self.secondary_ink;
        let gradient = (mode == LassoFillMode::Gradient)
            .then(|| GradientAxis::from_points(points))
            .flatten();
        let clip_poly = self.selection.as_ref().filter(|s| s.polygon().is_some());

        let mut capacity = MAX_TILES.saturating_sub(self.document.tile_count());
        let mut patch = Patch::new();
        let mut scratch = RowScratch::new(w);

        for row_idx in 0..h {
            let dy = y0 + row_idx as i32;
            if !scratch.rasterize_row(&edges, dy, x0)? {
                continue;
            }
            let mut x = 0;
            while x < w {
                if scratch.cov[x] == 0 {
                    x += 1;
                    continue;
                }
                let mut r = x + 1;
                while r < w && scratch.cov[r] != 0 {
                    r += 1;
                }
                let mut l = x;
                while l < r {
                    let dx = x0 + l as i32;
                    let (key, start) = TileKey::address(dx, dy);
                    let n = (r - l).min(EDGE as usize - dx.rem_euclid(EDGE as i32) as usize);
                    let source = layer.raster().get(&key);
                    if (mode == LassoFillMode::Cut || alpha_locked) && source.is_none() {
                        l += n;
                        continue;
                    }
                    if let Entry::Vacant(slot) = patch.entry(key) {
                        let tile = match source {
                            Some(existing) => existing.clone(),
                            None => {
                                capacity = capacity
                                    .checked_sub(1)
                                    .ok_or("Lasso fill exceeds document memory limit")?;
                                Tile::default()
                            }
                        };
                        slot.insert(Some(tile));
                    }
                    let dst = patch
                        .get_mut(&key)
                        .and_then(Option::as_mut)
                        .expect("lasso fill tile exists");
                    let pixels = dst.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
                    for (i, pixel) in pixels.iter_mut().enumerate() {
                        let px = dx + i as i32;
                        if clip_poly.is_some_and(|s| !s.contains(px, dy)) {
                            continue;
                        }
                        let cov = scratch.cov[l + i];
                        let eff_alpha = ((u32::from(ink_alpha) * u32::from(cov) + 127) / 255) as u8;
                        if eff_alpha == 0 {
                            continue;
                        }
                        *pixel = match mode {
                            LassoFillMode::Cut => cut_pixel(*pixel, eff_alpha),
                            LassoFillMode::Paint => paint_pixel(
                                [primary[0], primary[1], primary[2], eff_alpha],
                                *pixel,
                                alpha_locked,
                            ),
                            LassoFillMode::Gradient => {
                                let rgb = if let Some(axis) = gradient {
                                    mix_rgb(primary, secondary, axis.mix_at(px, dy))
                                } else {
                                    [primary[0], primary[1], primary[2]]
                                };
                                paint_pixel(
                                    [rgb[0], rgb[1], rgb[2], eff_alpha],
                                    *pixel,
                                    alpha_locked,
                                )
                            }
                        };
                    }
                    l += n;
                }
                x = r;
            }
        }

        patch.retain(|key, tile_opt| {
            let tile = tile_opt.as_mut().expect("lasso fill tile exists");
            tile.compact();
            let prev = layer.raster().get(key);
            if tile.is_blank() {
                if prev.is_none() {
                    return false;
                }
                *tile_opt = None;
                return true;
            }
            prev != Some(&*tile)
        });

        if !patch.is_empty() {
            self.apply(mode.history_label(), Change::Pixels(layer_id, patch));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::{Point, Rect};

    use crate::document::Document;
    use crate::editor::{LassoFillMode, Selection, Session};

    fn new_session() -> Session {
        let doc = Document::new("Lasso".into(), 128, 128).unwrap();
        let mut s = Session::new(doc);
        s.brush.ink = [220, 60, 40, 255];
        s.secondary_ink = [40, 180, 240, 255];
        s.brush.opacity = 100;
        s
    }

    #[test]
    fn lasso_fill_paints_antialiased_shape_and_cuts_cleanly_with_one_undo() {
        let mut s = new_session();
        let diamond = [
            Point::new(64., 16.),
            Point::new(112., 64.),
            Point::new(64., 112.),
            Point::new(16., 64.),
        ];
        s.commit_lasso_fill(&diamond, LassoFillMode::Paint).unwrap();

        assert_eq!(s.past().next(), Some("Lasso fill"));
        assert_eq!(s.current_layer().pixel(64, 64), Some([220, 60, 40, 255]));
        assert_eq!(s.current_layer().pixel(8, 8).unwrap_or_default()[3], 0);
        // Slanted diagonal edge has partial anti-aliased coverage (0 < a < 255).
        let edge_alpha = (16..64)
            .filter_map(|x| s.current_layer().pixel(x, 80 - x).map(|p| p[3]))
            .find(|&a| a > 0 && a < 255);
        assert!(
            edge_alpha.is_some(),
            "slanted polygon edge should be anti-aliased"
        );

        let hole = [
            Point::new(50., 50.),
            Point::new(78., 50.),
            Point::new(78., 78.),
            Point::new(50., 78.),
        ];
        s.commit_lasso_fill(&hole, LassoFillMode::Cut).unwrap();
        assert_eq!(s.past().next(), Some("Lasso cut"));
        assert_eq!(s.current_layer().pixel(64, 64), Some([0, 0, 0, 0]));
        assert_eq!(s.current_layer().pixel(64, 30), Some([220, 60, 40, 255]));

        s.undo();
        assert_eq!(s.current_layer().pixel(64, 64), Some([220, 60, 40, 255]));
        s.undo();
        assert_eq!(s.current_layer().tile_count(), 0);
    }

    #[test]
    fn lasso_gradient_blends_root_to_tip_even_when_closing_loop() {
        let mut s = new_session();
        // Hair-lock loop: starts at root (64, 10), sweeps down to tip (64, 118), loops back up.
        let lock = [
            Point::new(64., 10.),
            Point::new(42., 60.),
            Point::new(64., 118.),
            Point::new(86., 60.),
        ];
        s.commit_lasso_fill(&lock, LassoFillMode::Gradient).unwrap();
        assert_eq!(s.past().next(), Some("Lasso gradient"));

        let root = s.current_layer().pixel(64, 18).unwrap();
        let mid = s.current_layer().pixel(64, 64).unwrap();
        let tip = s.current_layer().pixel(64, 110).unwrap();
        // Root stays close to primary red; tip shifts strongly toward secondary cyan.
        assert!(
            root[0] > mid[0] && mid[0] > tip[0],
            "red should fall root->tip: {root:?} {mid:?} {tip:?}"
        );
        assert!(
            root[2] < mid[2] && mid[2] < tip[2],
            "blue should rise root->tip: {root:?} {mid:?} {tip:?}"
        );
    }

    #[test]
    fn lasso_fill_respects_selection_and_alpha_lock() {
        let mut s = new_session();
        s.selection = Some(Selection::from(Rect::new(0., 0., 64., 128.)));
        let full = [
            Point::new(10., 10.),
            Point::new(118., 10.),
            Point::new(118., 118.),
            Point::new(10., 118.),
        ];
        s.commit_lasso_fill(&full, LassoFillMode::Paint).unwrap();
        assert_eq!(s.current_layer().pixel(32, 64), Some([220, 60, 40, 255]));
        assert_eq!(s.current_layer().pixel(96, 64).unwrap_or_default()[3], 0);

        s.selection = None;
        s.toggle_alpha_lock().unwrap();
        assert!(s.commit_lasso_fill(&full, LassoFillMode::Cut).is_err());
        s.brush.ink = [40, 120, 230, 255];
        s.commit_lasso_fill(&full, LassoFillMode::Paint).unwrap();
        assert_eq!(s.current_layer().pixel(32, 64), Some([40, 120, 230, 255]));
        assert_eq!(s.current_layer().pixel(96, 64).unwrap_or_default()[3], 0);
    }
}
