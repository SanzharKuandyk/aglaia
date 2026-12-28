//! Multi-layer Liquify warp using a sparse 4 px inverse displacement field.
//!
//! Pixels are always resampled directly from an immutable snapshot of each
//! target layer's original tiles, so repeated strokes keep lineart crisp and
//! `Reconstruct` cleanly restores un-warped pixels. Committing produces a
//! single atomic `Change::MultiPixels` undo entry.

use std::collections::{BTreeMap, BTreeSet};

use xilem::kurbo::{Point, Rect, Vec2};

use crate::{
    document::{Document, EDGE, LayerId, MAX_TILES, Tile, TileKey, clip_group_end},
    editor::Selection,
};

use super::{
    Session,
    draft::{ActiveDraft, DraftHistory, DraftMode, DraftStep},
    history::{Change, History, Patch},
    prefs::{LIQUIFY_DEFAULT_DIAMETER, ToolPrefs},
};

const GRID_STEP: i32 = 4;
const GRID_SIDE: usize = (EDGE as usize) / (GRID_STEP as usize);
const GRID_CELLS: usize = GRID_SIDE * GRID_SIDE;
const MAX_DISPLACEMENT_PX: f32 = 512.;
const PUSH_GAIN: f64 = 0.85;
const PINCH_EXPAND_RATE: f64 = 0.14;
const TWIRL_RADIANS: f64 = 0.24;
const RECONSTRUCT_RATE: f64 = 0.48;

pub const LIQUIFY_DIAMETER_MIN: u32 = 24;
pub const LIQUIFY_DIAMETER_MAX: u32 = 400;
pub const LIQUIFY_STRENGTH_MIN: u8 = 10;
pub const LIQUIFY_STRENGTH_MAX: u8 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiquifyMode {
    #[default]
    Push,
    Pinch,
    Expand,
    Twirl,
    Reconstruct,
}

impl LiquifyMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Push => "Push",
            Self::Pinch => "Pinch",
            Self::Expand => "Expand",
            Self::Twirl => "Twirl",
            Self::Reconstruct => "Restore",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiquifyScope {
    #[default]
    Active,
    Clipped,
    Visible,
}

impl LiquifyScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Clipped => "Clipped",
            Self::Visible => "All visible",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Active => Self::Clipped,
            Self::Clipped => Self::Visible,
            Self::Visible => Self::Active,
        }
    }
}

struct LiquifyTarget {
    layer: LayerId,
    original: BTreeMap<TileKey, Tile>,
    alpha_locked: bool,
}

type FieldTile = Box<[[f32; 2]; GRID_CELLS]>;
type FieldMap = BTreeMap<TileKey, FieldTile>;

struct LiquifyFieldDelta {
    tiles: BTreeMap<TileKey, Option<FieldTile>>,
}

struct LiquifyFieldTarget<'a> {
    field: &'a mut FieldMap,
    dirty: &'a mut BTreeSet<TileKey>,
}

impl DraftStep<LiquifyFieldTarget<'_>> for LiquifyFieldDelta {
    fn exchange(&mut self, target: &mut LiquifyFieldTarget<'_>) {
        for (key, saved) in &mut self.tiles {
            *saved = match saved.take() {
                Some(tile) => target.field.insert(*key, tile),
                None => target.field.remove(key),
            };
            // Bilinear field sampling reads (gx+1, gy+1), so a grid tile edit
            // can also influence the adjacent west/north pixel tiles.
            for dy in -1..=0 {
                for dx in -1..=0 {
                    target.dirty.insert(TileKey {
                        x: key.x + dx,
                        y: key.y + dy,
                    });
                }
            }
        }
    }
}

pub struct LiquifyDraft {
    pub mode: LiquifyMode,
    pub scope: LiquifyScope,
    pub diameter: u32,
    pub strength: u8,
    pub reverse: bool,
    targets: Vec<LiquifyTarget>,
    field: FieldMap,
    touched_tiles: BTreeSet<TileKey>,
    selection: Option<Selection>,
    modified: bool,
    history: DraftHistory<LiquifyFieldDelta>,
    pending_stroke: Option<BTreeMap<TileKey, Option<FieldTile>>>,
}

impl LiquifyDraft {
    pub fn target_count(&self) -> usize {
        self.targets.len()
    }

    pub fn is_modified(&self) -> bool {
        self.modified
    }

    pub fn set_diameter(&mut self, diameter: u32) {
        self.diameter = diameter.clamp(LIQUIFY_DIAMETER_MIN, LIQUIFY_DIAMETER_MAX);
    }

    pub fn step_diameter(&mut self, increase: bool) {
        let step: i32 = if increase {
            if self.diameter < 80 { 8 } else { 16 }
        } else if self.diameter <= 80 {
            -8
        } else {
            -16
        };
        let next = (self.diameter as i32 + step)
            .clamp(LIQUIFY_DIAMETER_MIN as i32, LIQUIFY_DIAMETER_MAX as i32)
            as u32;
        self.diameter = next;
    }

    pub fn set_strength(&mut self, strength: u8) {
        self.strength = strength.clamp(LIQUIFY_STRENGTH_MIN, LIQUIFY_STRENGTH_MAX);
    }

    pub(super) fn finish_stroke(&mut self) {
        let Some(mut before_tiles) = self.pending_stroke.take() else {
            return;
        };
        let keys: Vec<TileKey> = before_tiles.keys().copied().collect();
        for key in keys {
            if self
                .field
                .get(&key)
                .is_some_and(|tile| tile.iter().all(|&v| v == [0., 0.]))
            {
                self.field.remove(&key);
            }
        }
        before_tiles.retain(|key, before| {
            let after = self.field.get(key).map(Box::as_ref);
            before.as_deref() != after
        });
        if !before_tiles.is_empty() {
            self.history.record(LiquifyFieldDelta {
                tiles: before_tiles,
            });
        }
        self.modified = !self.field.is_empty();
    }

    fn apply_history_step(&mut self, doc: &mut Document, redo: bool) -> bool {
        self.finish_stroke();
        let mut dirty = BTreeSet::new();
        let changed = {
            let mut target = LiquifyFieldTarget {
                field: &mut self.field,
                dirty: &mut dirty,
            };
            if redo {
                self.history.redo(&mut target)
            } else {
                self.history.undo(&mut target)
            }
        };
        if !changed {
            return false;
        }
        self.modified = !self.field.is_empty();
        if self.field.is_empty() {
            restore_targets(doc, &self.targets, &self.touched_tiles);
        } else if !dirty.is_empty() {
            let keys: Vec<TileKey> = dirty.into_iter().collect();
            resample_keys(doc, self, &keys);
        }
        true
    }
}

impl DraftMode for LiquifyDraft {
    fn is_modified(&self) -> bool {
        self.modified
    }

    fn can_undo(&self) -> bool {
        self.pending_stroke.is_some() || self.history.can_undo()
    }

    fn can_redo(&self) -> bool {
        self.pending_stroke.is_none() && self.history.can_redo()
    }

    fn undo(&mut self, doc: &mut Document) -> bool {
        self.apply_history_step(doc, false)
    }

    fn redo(&mut self, doc: &mut Document) -> bool {
        self.apply_history_step(doc, true)
    }

    fn reset(&mut self, doc: &mut Document) {
        self.finish_stroke();
        if self.field.is_empty() {
            return;
        }
        let tiles = std::mem::take(&mut self.field)
            .into_iter()
            .map(|(k, v)| (k, Some(v)))
            .collect();
        self.history.record(LiquifyFieldDelta { tiles });
        restore_targets(doc, &self.targets, &self.touched_tiles);
        self.modified = false;
    }

    fn sync_prefs(&self, prefs: &mut ToolPrefs) {
        prefs.liquify.mode = self.mode;
        prefs.liquify.diameter = self.diameter;
        prefs.liquify.strength = self.strength;
        prefs.liquify.reverse = self.reverse;
    }

    fn cancel(self, doc: &mut Document, _active: &mut LayerId, _selection: &mut Option<Selection>) {
        restore_targets(doc, &self.targets, &self.touched_tiles);
    }

    fn commit(
        mut self,
        doc: &mut Document,
        _active: &mut LayerId,
        history: &mut History,
        _selection: &mut Option<Selection>,
    ) -> Result<(), &'static str> {
        self.finish_stroke();
        if !self.modified || self.touched_tiles.is_empty() {
            restore_targets(doc, &self.targets, &self.touched_tiles);
            return Ok(());
        }
        let mut patches: Vec<(LayerId, Patch)> = Vec::new();
        for target in &self.targets {
            let layer = doc.layer(target.layer).expect("target exists");
            let mut patch = Patch::new();
            for &key in &self.touched_tiles {
                let before = target.original.get(&key);
                let after = layer.raster().get(&key);
                if before != after {
                    patch.insert(key, before.cloned());
                }
            }
            if !patch.is_empty() {
                patches.push((target.layer, patch));
            }
        }
        if patches.is_empty() {
            return Ok(());
        }
        let change = if patches.len() == 1 {
            let (id, patch) = patches.into_iter().next().expect("checked");
            Change::Pixels(id, patch)
        } else {
            Change::MultiPixels(patches)
        };
        history.record("Liquify", change, doc);
        Ok(())
    }
}

fn target_ids(doc: &Document, active: LayerId, scope: LiquifyScope) -> Vec<LayerId> {
    let editable_raster = |l: &crate::document::Layer| {
        l.is_raster() && doc.is_layer_visible(l) && !doc.is_layer_locked(l)
    };
    match scope {
        LiquifyScope::Active => doc
            .layer(active)
            .filter(|l| editable_raster(l))
            .map(|l| vec![l.id])
            .unwrap_or_default(),
        LiquifyScope::Clipped => {
            let Some(pos) = doc.layers.iter().position(|l| l.id == active) else {
                return Vec::new();
            };
            if doc.layers[pos].is_folder() {
                return Vec::new();
            }
            // Walk down to the unclipped base within the same folder boundary.
            let mut base = pos;
            while base > 0
                && doc.layers[base].clipped
                && !doc.layers[base - 1].is_folder()
                && doc.layers[base - 1].parent == doc.layers[base].parent
            {
                base -= 1;
            }
            let end = clip_group_end(&doc.layers, base);
            doc.layers[base..end]
                .iter()
                .filter(|l| editable_raster(l))
                .map(|l| l.id)
                .collect()
        }
        LiquifyScope::Visible => doc
            .layers
            .iter()
            .filter(|l| editable_raster(l))
            .map(|l| l.id)
            .collect(),
    }
}

fn snapshot_targets(doc: &Document, ids: &[LayerId]) -> Vec<LiquifyTarget> {
    ids.iter()
        .filter_map(|&id| {
            let layer = doc.layer(id)?;
            Some(LiquifyTarget {
                layer: id,
                original: layer.raster().clone(),
                alpha_locked: layer.alpha_locked,
            })
        })
        .collect()
}

fn grid_key(gx: i32, gy: i32) -> (TileKey, usize) {
    let tx = gx.div_euclid(GRID_SIDE as i32);
    let ty = gy.div_euclid(GRID_SIDE as i32);
    let lx = gx.rem_euclid(GRID_SIDE as i32) as usize;
    let ly = gy.rem_euclid(GRID_SIDE as i32) as usize;
    (TileKey { x: tx, y: ty }, ly * GRID_SIDE + lx)
}

fn grid_get(field: &BTreeMap<TileKey, Box<[[f32; 2]; GRID_CELLS]>>, gx: i32, gy: i32) -> [f32; 2] {
    let (key, idx) = grid_key(gx, gy);
    field.get(&key).map_or([0., 0.], |cell| cell[idx])
}

fn grid_set(
    field: &mut BTreeMap<TileKey, Box<[[f32; 2]; GRID_CELLS]>>,
    gx: i32,
    gy: i32,
    value: [f32; 2],
) {
    let (key, idx) = grid_key(gx, gy);
    if value == [0., 0.] {
        if let Some(cell) = field.get_mut(&key) {
            cell[idx] = [0., 0.];
        }
        return;
    }
    let cell = field
        .entry(key)
        .or_insert_with(|| Box::new([[0.; 2]; GRID_CELLS]));
    cell[idx] = value;
}

fn sample_field(
    field: &BTreeMap<TileKey, Box<[[f32; 2]; GRID_CELLS]>>,
    px: f64,
    py: f64,
) -> [f32; 2] {
    if field.is_empty() {
        return [0., 0.];
    }
    let fx = px / f64::from(GRID_STEP);
    let fy = py / f64::from(GRID_STEP);
    let gx0 = fx.floor() as i32;
    let gy0 = fy.floor() as i32;
    let tx = (fx - f64::from(gx0)) as f32;
    let ty = (fy - f64::from(gy0)) as f32;

    let d00 = grid_get(field, gx0, gy0);
    let d10 = grid_get(field, gx0 + 1, gy0);
    let d01 = grid_get(field, gx0, gy0 + 1);
    let d11 = grid_get(field, gx0 + 1, gy0 + 1);

    let top_x = d00[0] + (d10[0] - d00[0]) * tx;
    let top_y = d00[1] + (d10[1] - d00[1]) * tx;
    let bot_x = d01[0] + (d11[0] - d01[0]) * tx;
    let bot_y = d01[1] + (d11[1] - d01[1]) * tx;
    [top_x + (bot_x - top_x) * ty, top_y + (bot_y - top_y) * ty]
}

fn pixel_from_map(tiles: &BTreeMap<TileKey, Tile>, x: i32, y: i32) -> [u8; 4] {
    let (key, offset) = TileKey::address(x, y);
    tiles.get(&key).map_or([0; 4], |tile| tile.pixel(offset))
}

fn sample_original_bilinear(tiles: &BTreeMap<TileKey, Tile>, sx: f64, sy: f64) -> [u8; 4] {
    let fx = sx - 0.5;
    let fy = sy - 0.5;
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - f64::from(x0);
    let ty = fy - f64::from(y0);

    let p00 = pixel_from_map(tiles, x0, y0);
    let p10 = pixel_from_map(tiles, x0 + 1, y0);
    let p01 = pixel_from_map(tiles, x0, y0 + 1);
    let p11 = pixel_from_map(tiles, x0 + 1, y0 + 1);
    if p00[3] == 0 && p10[3] == 0 && p01[3] == 0 && p11[3] == 0 {
        return [0; 4];
    }

    let weights = [
        (1. - tx) * (1. - ty),
        tx * (1. - ty),
        (1. - tx) * ty,
        tx * ty,
    ];
    let samples = [p00, p10, p01, p11];
    let (mut r, mut g, mut b, mut a) = (0., 0., 0., 0.);
    for (p, w) in samples.into_iter().zip(weights) {
        let pa = f64::from(p[3]) / 255. * w;
        r += f64::from(p[0]) * pa;
        g += f64::from(p[1]) * pa;
        b += f64::from(p[2]) * pa;
        a += pa;
    }
    if a <= 1. / 510. {
        return [0; 4];
    }
    [
        (r / a).round().clamp(0., 255.) as u8,
        (g / a).round().clamp(0., 255.) as u8,
        (b / a).round().clamp(0., 255.) as u8,
        (a * 255.).round().clamp(0., 255.) as u8,
    ]
}

fn clamp_disp(dx: f32, dy: f32) -> [f32; 2] {
    let mag = dx.hypot(dy);
    if mag > MAX_DISPLACEMENT_PX {
        let s = MAX_DISPLACEMENT_PX / mag;
        [dx * s, dy * s]
    } else {
        [dx, dy]
    }
}

fn apply_substep(
    draft: &mut LiquifyDraft,
    from: Point,
    to: Point,
    pressure: f64,
    bounds: Rect,
) -> Option<Rect> {
    let radius = f64::from(draft.diameter) * 0.5;
    let delta = to - from;
    if draft.mode == LiquifyMode::Push && delta.hypot2() < 1e-6 {
        return None;
    }
    let strength_k = (f64::from(draft.strength) / 100.) * (0.35 + 0.65 * pressure.clamp(0.1, 1.));
    let area =
        Rect::new(to.x - radius, to.y - radius, to.x + radius, to.y + radius).intersect(bounds);
    let area = match &draft.selection {
        Some(sel) => area.intersect(sel.bounds),
        None => area,
    };
    if area.width() <= 0. || area.height() <= 0. {
        return None;
    }

    let gx0 = (area.x0.floor() as i32).div_euclid(GRID_STEP);
    let gx1 = (area.x1.ceil() as i32).div_euclid(GRID_STEP) + 1;
    let gy0 = (area.y0.floor() as i32).div_euclid(GRID_STEP);
    let gy1 = (area.y1.ceil() as i32).div_euclid(GRID_STEP) + 1;

    let mut updates = Vec::with_capacity(((gx1 - gx0 + 1) * (gy1 - gy0 + 1)).max(0) as usize);
    for gy in gy0..=gy1 {
        let py = f64::from(gy * GRID_STEP);
        for gx in gx0..=gx1 {
            let px = f64::from(gx * GRID_STEP);
            if let Some(sel) = &draft.selection
                && !sel.contains(gx * GRID_STEP, gy * GRID_STEP)
            {
                continue;
            }
            let v = Vec2::new(px - to.x, py - to.y);
            let dist = v.hypot();
            if dist >= radius {
                continue;
            }
            let t = 1. - (dist / radius).powi(2);
            let falloff = t * t;
            let next = match draft.mode {
                LiquifyMode::Push => {
                    let step = delta * (falloff * strength_k * PUSH_GAIN);
                    let src = Point::new(px - step.x, py - step.y);
                    let old = sample_field(&draft.field, src.x, src.y);
                    clamp_disp(old[0] - step.x as f32, old[1] - step.y as f32)
                }
                LiquifyMode::Pinch => {
                    if dist < 1e-4 {
                        continue;
                    }
                    let dir = v / dist;
                    let step = -dir * (falloff * dist * PINCH_EXPAND_RATE * strength_k);
                    let src = Point::new(px - step.x, py - step.y);
                    let old = sample_field(&draft.field, src.x, src.y);
                    clamp_disp(old[0] - step.x as f32, old[1] - step.y as f32)
                }
                LiquifyMode::Expand => {
                    if dist < 1e-4 {
                        continue;
                    }
                    let dir = v / dist;
                    let step = dir * (falloff * dist * PINCH_EXPAND_RATE * strength_k);
                    let src = Point::new(px - step.x, py - step.y);
                    let old = sample_field(&draft.field, src.x, src.y);
                    clamp_disp(old[0] - step.x as f32, old[1] - step.y as f32)
                }
                LiquifyMode::Twirl => {
                    let sign = if draft.reverse { -1. } else { 1. };
                    let angle = -sign * falloff * TWIRL_RADIANS * strength_k;
                    let (sin, cos) = angle.sin_cos();
                    let rx = v.x * cos - v.y * sin;
                    let ry = v.x * sin + v.y * cos;
                    let src = Point::new(to.x + rx, to.y + ry);
                    let step = Vec2::new(px - src.x, py - src.y);
                    let old = sample_field(&draft.field, src.x, src.y);
                    clamp_disp(old[0] - step.x as f32, old[1] - step.y as f32)
                }
                LiquifyMode::Reconstruct => {
                    let old = grid_get(&draft.field, gx, gy);
                    if old == [0., 0.] {
                        continue;
                    }
                    let keep = (1. - falloff * strength_k * RECONSTRUCT_RATE).clamp(0., 1.) as f32;
                    let nx = old[0] * keep;
                    let ny = old[1] * keep;
                    if nx.hypot(ny) < 0.05 {
                        [0., 0.]
                    } else {
                        [nx, ny]
                    }
                }
            };
            updates.push((gx, gy, next));
        }
    }

    if updates.is_empty() {
        return None;
    }
    let pending = draft.pending_stroke.get_or_insert_with(BTreeMap::new);
    for &(gx, gy, _) in &updates {
        let (key, _) = grid_key(gx, gy);
        pending
            .entry(key)
            .or_insert_with(|| draft.field.get(&key).cloned());
    }
    for (gx, gy, val) in updates {
        grid_set(&mut draft.field, gx, gy, val);
    }
    draft.modified = true;
    Some(
        area.inflate(f64::from(GRID_STEP), f64::from(GRID_STEP))
            .intersect(bounds),
    )
}

fn resample_keys(doc: &mut Document, draft: &mut LiquifyDraft, keys: &[TileKey]) {
    let paint_bounds = doc.paint_bounds();
    let mut tile_budget = doc.tile_count();
    for target in &draft.targets {
        let layer = doc.layer_mut(target.layer);
        let mut changed_any = false;
        for &key in keys {
            if target.alpha_locked && !target.original.contains_key(&key) {
                continue;
            }
            let orig_tile = target.original.get(&key);
            let mut out = Tile::default();
            let dst_bytes = out.edit();
            let base_x = key.x * EDGE as i32;
            let base_y = key.y * EDGE as i32;
            for ly in 0..EDGE as i32 {
                let py = base_y + ly;
                for lx in 0..EDGE as i32 {
                    let px = base_x + lx;
                    let idx = ((ly as usize) * (EDGE as usize) + (lx as usize)) * 4;
                    let orig_px = orig_tile.map_or([0; 4], |t| t.pixel(idx));
                    if !paint_bounds.contains(Point::new(f64::from(px) + 0.5, f64::from(py) + 0.5))
                    {
                        dst_bytes[idx..idx + 4].copy_from_slice(&orig_px);
                        continue;
                    }
                    if let Some(sel) = &draft.selection
                        && !sel.contains(px, py)
                    {
                        dst_bytes[idx..idx + 4].copy_from_slice(&orig_px);
                        continue;
                    }
                    if target.alpha_locked && orig_px[3] == 0 {
                        continue;
                    }
                    let [dx, dy] = sample_field(&draft.field, f64::from(px), f64::from(py));
                    let mut sampled = if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
                        orig_px
                    } else {
                        sample_original_bilinear(
                            &target.original,
                            f64::from(px) + 0.5 + f64::from(dx),
                            f64::from(py) + 0.5 + f64::from(dy),
                        )
                    };
                    if target.alpha_locked {
                        if sampled[3] == 0 {
                            sampled = orig_px;
                        } else if sampled[3] < 255 {
                            let w = u32::from(sampled[3]);
                            let inv = 255 - w;
                            for c in 0..3 {
                                sampled[c] = ((u32::from(sampled[c]) * w
                                    + u32::from(orig_px[c]) * inv
                                    + 127)
                                    / 255) as u8;
                            }
                            sampled[3] = orig_px[3];
                        } else {
                            sampled[3] = orig_px[3];
                        }
                    }
                    dst_bytes[idx..idx + 4].copy_from_slice(&sampled);
                }
            }
            out.compact();
            let existed = layer.raster().contains_key(&key);
            if out.is_blank() {
                if existed {
                    layer.raster_mut().remove(&key);
                    tile_budget = tile_budget.saturating_sub(1);
                }
            } else {
                if !existed {
                    if tile_budget >= MAX_TILES {
                        continue;
                    }
                    tile_budget += 1;
                }
                layer.raster_mut().insert(key, out);
            }
            draft.touched_tiles.insert(key);
            changed_any = true;
        }
        if changed_any {
            layer.content_epoch += 1;
        }
    }
}

fn keys_in_rect(rect: Rect) -> Vec<TileKey> {
    if rect.width() <= 0. || rect.height() <= 0. {
        return Vec::new();
    }
    let tx0 = (rect.x0.floor() as i32).div_euclid(EDGE as i32);
    let tx1 = ((rect.x1.ceil() as i32) - 1).div_euclid(EDGE as i32);
    let ty0 = (rect.y0.floor() as i32).div_euclid(EDGE as i32);
    let ty1 = ((rect.y1.ceil() as i32) - 1).div_euclid(EDGE as i32);
    let mut keys = Vec::new();
    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            keys.push(TileKey { x: tx, y: ty });
        }
    }
    keys
}

fn restore_targets(doc: &mut Document, targets: &[LiquifyTarget], touched: &BTreeSet<TileKey>) {
    if touched.is_empty() {
        return;
    }
    for target in targets {
        let layer = doc.layer_mut(target.layer);
        for &key in touched {
            match target.original.get(&key) {
                Some(tile) => {
                    layer.raster_mut().insert(key, tile.clone());
                }
                None => {
                    layer.raster_mut().remove(&key);
                }
            }
        }
        layer.content_epoch += 1;
    }
}

impl Session {
    pub fn liquify_draft(&self) -> Option<&LiquifyDraft> {
        match &self.draft {
            Some(ActiveDraft::Liquify(draft)) => Some(draft),
            _ => None,
        }
    }

    pub fn liquify_draft_mut(&mut self) -> Option<&mut LiquifyDraft> {
        match &mut self.draft {
            Some(ActiveDraft::Liquify(draft)) => Some(draft),
            _ => None,
        }
    }

    pub fn begin_liquify(&mut self) -> Result<(), &'static str> {
        if self.liquify_draft().is_some() {
            return Ok(());
        }
        if self.draft.is_some() {
            self.commit_drafts()?;
        }
        if self.drawing() {
            return Err("Finish the current stroke first");
        }
        let prefs = self.tool_prefs.liquify;
        let mut scope = prefs.scope;
        let mut ids = target_ids(&self.document, self.active, scope);
        if ids.is_empty() && scope != LiquifyScope::Active {
            scope = LiquifyScope::Active;
            ids = target_ids(&self.document, self.active, scope);
        }
        if ids.is_empty() {
            scope = LiquifyScope::Visible;
            ids = target_ids(&self.document, self.active, scope);
        }
        if ids.is_empty() {
            return Err("Show and unlock at least one raster layer to liquify");
        }
        let targets = snapshot_targets(&self.document, &ids);
        self.draft = Some(ActiveDraft::Liquify(LiquifyDraft {
            mode: prefs.mode,
            scope,
            diameter: prefs.diameter,
            strength: prefs.strength,
            reverse: prefs.reverse,
            targets,
            field: BTreeMap::new(),
            touched_tiles: BTreeSet::new(),
            selection: self.selection.clone(),
            modified: false,
            history: DraftHistory::default(),
            pending_stroke: None,
        }));
        Ok(())
    }

    pub fn set_liquify_scope(&mut self, scope: LiquifyScope) -> Result<(), &'static str> {
        let ids = target_ids(&self.document, self.active, scope);
        if ids.is_empty() {
            return Err("No editable raster layers in that scope");
        }
        let Some(ActiveDraft::Liquify(mut draft)) = self.draft.take() else {
            return Ok(());
        };
        draft.finish_stroke();
        self.tool_prefs.liquify.scope = scope;
        if draft.scope == scope {
            self.draft = Some(ActiveDraft::Liquify(draft));
            return Ok(());
        }
        // Restore previously warped layers before switching target set.
        restore_targets(&mut self.document, &draft.targets, &draft.touched_tiles);
        draft.scope = scope;
        draft.targets = snapshot_targets(&self.document, &ids);
        let keys: Vec<TileKey> = draft.touched_tiles.iter().copied().collect();
        if !keys.is_empty() && !draft.field.is_empty() {
            resample_keys(&mut self.document, &mut draft, &keys);
        }
        self.draft = Some(ActiveDraft::Liquify(draft));
        Ok(())
    }

    pub fn liquify_dab(&mut self, from: Point, to: Point, pressure: f64) {
        let Some(ActiveDraft::Liquify(mut draft)) = self.draft.take() else {
            return;
        };
        let bounds = self.document.paint_bounds();
        let radius = f64::from(draft.diameter) * 0.5;
        let max_step = (radius * 0.22).max(4.);
        let dist = from.distance(to);
        let steps = ((dist / max_step).ceil() as usize).clamp(1, 32);

        let mut dirty: Option<Rect> = None;
        let mut prev = from;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let next = from.lerp(to, t);
            if let Some(area) = apply_substep(&mut draft, prev, next, pressure, bounds) {
                dirty = Some(match dirty {
                    Some(existing) => existing.union(area),
                    None => area,
                });
            }
            prev = next;
        }
        if let Some(rect) = dirty {
            let keys = keys_in_rect(rect);
            resample_keys(&mut self.document, &mut draft, &keys);
        }
        self.draft = Some(ActiveDraft::Liquify(draft));
    }

    pub fn end_liquify_stroke(&mut self) {
        if let Some(ActiveDraft::Liquify(draft)) = &mut self.draft {
            draft.finish_stroke();
            draft.sync_prefs(&mut self.tool_prefs);
        }
    }

    pub fn reset_liquify_diameter(&mut self) {
        if let Some(ActiveDraft::Liquify(draft)) = &mut self.draft {
            draft.set_diameter(LIQUIFY_DEFAULT_DIAMETER);
            draft.sync_prefs(&mut self.tool_prefs);
        }
    }

    pub fn reset_liquify(&mut self) {
        let Some(ActiveDraft::Liquify(mut draft)) = self.draft.take() else {
            return;
        };
        draft.reset(&mut self.document);
        draft.sync_prefs(&mut self.tool_prefs);
        self.draft = Some(ActiveDraft::Liquify(draft));
    }

    pub fn cancel_liquify(&mut self) {
        if !matches!(self.draft, Some(ActiveDraft::Liquify(_))) {
            return;
        }
        self.cancel_drafts();
    }

    pub fn commit_liquify(&mut self) {
        if !matches!(self.draft, Some(ActiveDraft::Liquify(_))) {
            return;
        }
        let _ = self.commit_drafts();
    }
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::{Point, Rect};

    use crate::{
        document::{Blend, Document},
        editor::Session,
    };

    use super::{LiquifyMode, LiquifyScope};

    fn paint_dot(session: &mut Session, center: Point, diameter: u32, color: [u8; 4]) {
        session.brush.diameter = diameter;
        session.brush.ink = color;
        session.brush.hardness = 100;
        session.brush.opacity = 100;
        session.brush.flow = 100;
        session.begin(center).unwrap();
        session.finish();
    }

    #[test]
    fn liquify_push_reconstruct_and_cancel_preserve_original_pixels() {
        let mut s = Session::new(Document::new("Liquify".into(), 256, 256).unwrap());
        paint_dot(&mut s, Point::new(100., 128.), 24, [20, 40, 220, 255]);
        assert_eq!(s.current_layer().pixel(130, 128), None);

        s.begin_liquify().unwrap();
        s.liquify_draft_mut().unwrap().diameter = 96;
        s.liquify_draft_mut().unwrap().strength = 100;
        // Push the blue dot rightward into x=130.
        s.liquify_dab(Point::new(100., 128.), Point::new(140., 128.), 1.);
        assert!(
            s.current_layer().pixel(128, 128).is_some_and(|p| p[3] > 80),
            "push should move blue pixels rightward"
        );

        // Reconstruct strokes pull displaced pixels back toward original.
        s.liquify_draft_mut().unwrap().mode = LiquifyMode::Reconstruct;
        for _ in 0..16 {
            s.liquify_dab(Point::new(128., 128.), Point::new(128., 128.), 1.);
        }
        assert!(
            s.current_layer().pixel(132, 128).map_or(0, |p| p[3]) < 10,
            "reconstruct should pull warped region back to blank"
        );

        // Cancel restores cleanly with zero history added.
        let before = s.past().len();
        s.cancel_liquify();
        assert_eq!(s.past().len(), before);
        assert_eq!(s.current_layer().pixel(130, 128), None);
        assert!(
            s.current_layer()
                .pixel(100, 128)
                .is_some_and(|p| p[3] > 200)
        );
    }

    #[test]
    fn liquify_pinch_and_expand_shrink_and_grow_silhouette() {
        let mut s = Session::new(Document::new("PinchExpand".into(), 256, 256).unwrap());
        paint_dot(&mut s, Point::new(128., 128.), 40, [200, 30, 30, 255]);
        let count_opaque = |s: &Session| {
            (88..168)
                .flat_map(|y| (88..168).map(move |x| (x, y)))
                .filter(|&(x, y)| s.current_layer().pixel(x, y).is_some_and(|p| p[3] > 128))
                .count()
        };
        let baseline = count_opaque(&s);

        s.begin_liquify().unwrap();
        s.liquify_draft_mut().unwrap().diameter = 120;
        s.liquify_draft_mut().unwrap().strength = 100;
        s.liquify_draft_mut().unwrap().mode = LiquifyMode::Expand;
        for _ in 0..8 {
            s.liquify_dab(Point::new(128., 128.), Point::new(128., 128.), 1.);
        }
        let expanded = count_opaque(&s);
        assert!(
            expanded > baseline + 100,
            "expand={expanded} base={baseline}"
        );

        s.reset_liquify();
        assert_eq!(count_opaque(&s), baseline);

        s.liquify_draft_mut().unwrap().mode = LiquifyMode::Pinch;
        for _ in 0..8 {
            s.liquify_dab(Point::new(128., 128.), Point::new(128., 128.), 1.);
        }
        let pinched = count_opaque(&s);
        assert!(
            pinched + 100 < baseline,
            "pinched={pinched} base={baseline}"
        );
    }

    #[test]
    fn multi_layer_liquify_warps_clipped_and_visible_layers_with_one_atomic_undo() {
        let mut s = Session::new(Document::new("Multi".into(), 256, 256).unwrap());
        let base_id = s.active();
        paint_dot(&mut s, Point::new(100., 128.), 24, [240, 180, 140, 255]);

        s.create_layer(false, Blend::Normal).unwrap();
        let shade_id = s.active();
        s.toggle_clip().unwrap();
        paint_dot(&mut s, Point::new(100., 128.), 24, [120, 60, 80, 255]);

        s.create_layer(false, Blend::Normal).unwrap();
        let line_id = s.active();
        paint_dot(&mut s, Point::new(100., 128.), 12, [10, 10, 20, 255]);

        s.begin_liquify().unwrap();
        s.set_liquify_scope(LiquifyScope::Visible).unwrap();
        assert_eq!(s.liquify_draft().unwrap().target_count(), 3);
        s.liquify_draft_mut().unwrap().diameter = 96;
        s.liquify_draft_mut().unwrap().strength = 100;
        s.liquify_dab(Point::new(100., 128.), Point::new(140., 128.), 1.);

        let past_before = s.past().len();
        s.commit_liquify();
        assert_eq!(s.past().len(), past_before + 1);
        assert_eq!(s.past().next(), Some("Liquify"));

        for id in [base_id, shade_id, line_id] {
            let moved = s
                .document
                .layer(id)
                .unwrap()
                .pixel(126, 128)
                .map_or(0, |p| p[3]);
            assert!(moved > 40, "layer {id:?} should move with multi-layer warp");
        }

        // One single Undo restores ALL three layers!
        s.undo();
        for id in [base_id, shade_id, line_id] {
            assert_eq!(
                s.document
                    .layer(id)
                    .unwrap()
                    .pixel(126, 128)
                    .map_or(0, |p| p[3]),
                0,
                "single undo should restore layer {id:?}"
            );
        }
        // One single Redo re-applies ALL three layers!
        s.redo();
        for id in [base_id, shade_id, line_id] {
            assert!(
                s.document
                    .layer(id)
                    .unwrap()
                    .pixel(126, 128)
                    .is_some_and(|p| p[3] > 40)
            );
        }
    }

    #[test]
    fn liquify_respects_active_selection_mask() {
        let mut s = Session::new(Document::new("Masked".into(), 256, 256).unwrap());
        paint_dot(&mut s, Point::new(100., 128.), 20, [30, 30, 30, 255]);
        paint_dot(&mut s, Point::new(180., 128.), 20, [30, 30, 30, 255]);
        let locked_before = s.current_layer().pixel(180, 128);

        s.selection = Some(Rect::new(60., 80., 145., 176.).into());
        s.begin_liquify().unwrap();
        s.liquify_draft_mut().unwrap().diameter = 120;
        s.liquify_draft_mut().unwrap().strength = 100;
        s.liquify_dab(Point::new(180., 128.), Point::new(220., 128.), 1.);
        s.commit_liquify();

        assert_eq!(
            s.current_layer().pixel(180, 128),
            locked_before,
            "pixels outside selection must stay untouched"
        );
    }

    #[test]
    fn liquify_strokes_and_reset_undo_redo_in_place_and_remember_prefs() {
        let mut s = Session::new(Document::new("LiquifyUndo".into(), 256, 256).unwrap());
        paint_dot(&mut s, Point::new(80., 128.), 24, [20, 40, 220, 255]);

        s.begin_liquify().unwrap();
        s.liquify_draft_mut().unwrap().set_diameter(168);
        s.liquify_draft_mut().unwrap().set_strength(95);
        s.liquify_draft_mut().unwrap().mode = LiquifyMode::Push;

        // Stroke 1: push rightward toward x=112.
        s.liquify_dab(Point::new(80., 128.), Point::new(112., 128.), 1.);
        s.end_liquify_stroke();
        let after_stroke_1 = s.current_layer().pixel(106, 128).map_or(0, |p| p[3]);
        assert!(after_stroke_1 > 60);

        // Stroke 2: push further rightward toward x=144.
        s.liquify_dab(Point::new(112., 128.), Point::new(144., 128.), 1.);
        s.end_liquify_stroke();
        let after_stroke_2 = s.current_layer().pixel(136, 128).map_or(0, |p| p[3]);
        assert!(after_stroke_2 > 40);

        // Undo stroke 2: stays inside Liquify and keeps stroke 1 intact.
        assert!(s.can_undo());
        s.undo();
        assert!(s.liquify_draft().is_some());
        assert_eq!(s.liquify_draft().unwrap().diameter, 168);
        assert!(s.current_layer().pixel(136, 128).map_or(0, |p| p[3]) < 15);
        assert!(s.current_layer().pixel(106, 128).map_or(0, |p| p[3]) > 60);

        // Redo restores stroke 2 inside Liquify.
        assert!(s.can_redo());
        s.redo();
        assert!(s.liquify_draft().is_some());
        assert!(s.current_layer().pixel(136, 128).map_or(0, |p| p[3]) > 40);

        // Reset clears pixels AND is itself undoable with Ctrl+Z.
        s.reset_liquify();
        assert!(!s.liquify_draft().unwrap().is_modified());
        assert_eq!(s.current_layer().pixel(136, 128).map_or(0, |p| p[3]), 0);
        s.undo();
        assert!(s.liquify_draft().unwrap().is_modified());
        assert!(s.current_layer().pixel(136, 128).map_or(0, |p| p[3]) > 40);

        // Undoing past step 0 stays cleanly in Liquify without exiting to Brush.
        s.undo();
        s.undo();
        assert!(!s.can_undo());
        s.undo();
        assert!(s.liquify_draft().is_some());

        // Exiting and re-entering Liquify remembers diameter, strength, and mode.
        s.liquify_draft_mut().unwrap().mode = LiquifyMode::Expand;
        s.cancel_liquify();
        assert!(s.liquify_draft().is_none());
        s.begin_liquify().unwrap();
        let reopened = s.liquify_draft().unwrap();
        assert_eq!(reopened.diameter, 168);
        assert_eq!(reopened.strength, 95);
        assert_eq!(reopened.mode, LiquifyMode::Expand);
    }
}
