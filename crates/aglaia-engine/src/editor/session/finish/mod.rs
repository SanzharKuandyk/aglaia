//! Live-preview finishing adjustments on the active raster layer:
//! Hue/Saturation/Lightness, Tone Curve, Gaussian Blur and Gradient Map.
//! Previews read from an Arc-shared snapshot and commit one undoable patch.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use crate::{
    document::{Document, LayerId, MAX_TILES, Tile, TileKey},
    editor::Selection,
};

use super::{
    Session,
    draft::{ActiveDraft, DraftHistory, DraftMode, DraftStep},
    history::{Change, History, Patch},
    prefs::ToolPrefs,
};

mod blur;
mod color;

use blur::BlurScratch;
pub use color::{CurveParams, GradientParams, GradientPreset, HsvParams};
use color::{apply_hsv, gradient_lut};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FinishMode {
    #[default]
    Color,
    Curve,
    Blur,
    Gradient,
}

impl FinishMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Color => "Color adjust",
            Self::Curve => "Tone curve",
            Self::Blur => "Gaussian blur",
            Self::Gradient => "Gradient map",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FinishState {
    mode: FinishMode,
    hsv: HsvParams,
    curve: CurveParams,
    blur_radius: u8,
    gradient: GradientParams,
}

impl DraftStep<FinishState> for FinishState {
    fn exchange(&mut self, target: &mut FinishState) {
        std::mem::swap(self, target);
    }
}

pub struct FinishDraft {
    pub layer: LayerId,
    pub mode: FinishMode,
    pub hsv: HsvParams,
    pub curve: CurveParams,
    pub blur_radius: u8,
    pub gradient: GradientParams,
    ink: [u8; 4],
    original: BTreeMap<TileKey, Tile>,
    selection: Option<Selection>,
    blur_scratch: BlurScratch,
    history: DraftHistory<FinishState>,
}

impl FinishDraft {
    fn state(&self) -> FinishState {
        FinishState {
            mode: self.mode,
            hsv: self.hsv,
            curve: self.curve,
            blur_radius: self.blur_radius,
            gradient: self.gradient,
        }
    }

    fn apply_state(&mut self, state: FinishState) {
        self.mode = state.mode;
        self.hsv = state.hsv;
        self.curve = state.curve;
        self.blur_radius = state.blur_radius;
        self.gradient = state.gradient;
    }

    fn record_step(&mut self, previous: FinishState, merge: Option<(u8, Duration)>) {
        if self.state() == previous {
            return;
        }
        match merge {
            Some((key, window)) => self.history.record_merged(previous, key, window),
            None => self.history.record(previous),
        }
    }

    pub fn reset_active(&mut self) {
        match self.mode {
            FinishMode::Color => self.hsv = HsvParams::default(),
            FinishMode::Curve => self.curve = CurveParams::default(),
            FinishMode::Blur => self.blur_radius = 0,
            FinishMode::Gradient => {
                self.gradient.strength = 0;
            }
        }
    }

    pub fn is_neutral(&self) -> bool {
        match self.mode {
            FinishMode::Color => self.hsv == HsvParams::default(),
            FinishMode::Curve => self.curve == CurveParams::default(),
            FinishMode::Blur => self.blur_radius == 0,
            FinishMode::Gradient => self.gradient.strength == 0,
        }
    }

    fn render(&mut self, doc: &mut Document) {
        let paint_bounds = doc.paint_bounds();
        let available = MAX_TILES
            .saturating_sub(doc.tile_count())
            .saturating_add(doc.layer(self.layer).map_or(0, |l| l.tile_count()));
        let next_tiles = if self.is_neutral() {
            self.original.clone()
        } else {
            match self.mode {
                FinishMode::Color => map_tiles(&self.original, self.selection.as_ref(), |p| {
                    apply_hsv(p, self.hsv)
                }),
                FinishMode::Curve => {
                    let (rl, gl, bl) = self.curve.luts();
                    map_tiles(&self.original, self.selection.as_ref(), |p| {
                        [
                            rl[p[0] as usize],
                            gl[p[1] as usize],
                            bl[p[2] as usize],
                            p[3],
                        ]
                    })
                }
                FinishMode::Gradient => {
                    let lut = gradient_lut(self.gradient.preset.stops(self.ink));
                    let strength = u32::from(self.gradient.strength);
                    map_tiles(&self.original, self.selection.as_ref(), |p| {
                        let luma = ((2126 * u32::from(p[0])
                            + 7152 * u32::from(p[1])
                            + 722 * u32::from(p[2])
                            + 5000)
                            / 10_000)
                            .min(255) as usize;
                        let mapped = lut[luma];
                        if strength == 100 {
                            [mapped[0], mapped[1], mapped[2], p[3]]
                        } else {
                            let inv = 100 - strength;
                            [
                                ((u32::from(p[0]) * inv + u32::from(mapped[0]) * strength + 50)
                                    / 100) as u8,
                                ((u32::from(p[1]) * inv + u32::from(mapped[1]) * strength + 50)
                                    / 100) as u8,
                                ((u32::from(p[2]) * inv + u32::from(mapped[2]) * strength + 50)
                                    / 100) as u8,
                                p[3],
                            ]
                        }
                    })
                }
                FinishMode::Blur => self.blur_scratch.blur_tiles(
                    &self.original,
                    self.selection.as_ref(),
                    paint_bounds,
                    self.blur_radius,
                    available,
                    doc.layer(self.layer).is_some_and(|l| l.alpha_locked),
                ),
            }
        };
        if let Some(layer) = doc.layers.iter_mut().find(|l| l.id == self.layer) {
            *layer.raster_mut() = next_tiles;
            layer.content_epoch += 1;
        }
    }
}

impl DraftMode for FinishDraft {
    fn is_modified(&self) -> bool {
        !self.is_neutral()
    }

    fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    fn undo(&mut self, doc: &mut Document) -> bool {
        let mut current = self.state();
        if !self.history.undo(&mut current) {
            return false;
        }
        self.apply_state(current);
        self.render(doc);
        true
    }

    fn redo(&mut self, doc: &mut Document) -> bool {
        let mut current = self.state();
        if !self.history.redo(&mut current) {
            return false;
        }
        self.apply_state(current);
        self.render(doc);
        true
    }

    fn reset(&mut self, doc: &mut Document) {
        let previous = self.state();
        self.reset_active();
        self.record_step(previous, None);
        self.render(doc);
    }

    fn sync_prefs(&self, prefs: &mut ToolPrefs) {
        prefs.finish.mode = self.mode;
        prefs.finish.gradient_preset = self.gradient.preset;
    }

    fn cancel(self, doc: &mut Document, _active: &mut LayerId, _selection: &mut Option<Selection>) {
        if let Some(layer) = doc.layers.iter_mut().find(|l| l.id == self.layer) {
            *layer.raster_mut() = self.original;
            layer.content_epoch += 1;
        }
    }

    fn commit(
        self,
        doc: &mut Document,
        _active: &mut LayerId,
        history: &mut History,
        _selection: &mut Option<Selection>,
    ) -> Result<(), &'static str> {
        let label = self.mode.label();
        let Some(layer) = doc.layers.iter_mut().find(|l| l.id == self.layer) else {
            return Ok(());
        };
        let mut before = Patch::new();
        for (key, old_tile) in &self.original {
            if layer.raster().get(key) != Some(old_tile) {
                before.insert(*key, Some(old_tile.clone()));
            }
        }
        for key in layer.raster().keys() {
            if !self.original.contains_key(key) {
                before.insert(*key, None);
            }
        }
        if !before.is_empty() {
            layer.content_epoch += 1;
            history.record(label, Change::Pixels(self.layer, before), doc);
        }
        Ok(())
    }
}

impl Session {
    pub fn finish_draft(&self) -> Option<&FinishDraft> {
        match &self.draft {
            Some(ActiveDraft::Finish(draft)) => Some(draft),
            _ => None,
        }
    }

    pub fn begin_finish(&mut self) -> Result<(), &'static str> {
        if self.finish_draft().is_some() {
            return Ok(());
        }
        if self.draft.is_some() {
            self.commit_drafts()?;
        }
        if self.drawing() {
            return Err("Finish the current stroke first");
        }
        self.require_editable()?;
        let layer = self.current_layer();
        if !layer.is_raster() {
            return Err("Choose a raster layer for color and finish adjustments");
        }
        if !self.document.is_layer_visible(layer) {
            return Err("Show the selected layer before adjusting");
        }
        let prefs = self.tool_prefs.finish;
        let gradient = GradientParams {
            preset: prefs.gradient_preset,
            strength: if prefs.mode == FinishMode::Gradient {
                0
            } else {
                100
            },
        };
        self.draft = Some(ActiveDraft::Finish(FinishDraft {
            layer: self.active,
            mode: prefs.mode,
            hsv: HsvParams::default(),
            curve: CurveParams::default(),
            blur_radius: 0,
            gradient,
            ink: self.brush.ink,
            original: layer.raster().clone(),
            selection: self.selection.clone(),
            blur_scratch: BlurScratch::default(),
            history: DraftHistory::default(),
        }));
        Ok(())
    }

    pub fn update_finish(&mut self, edit: impl FnOnce(&mut FinishDraft)) {
        self.apply_finish_edit(None, edit);
    }

    pub fn update_finish_scrub(&mut self, control_id: u8, edit: impl FnOnce(&mut FinishDraft)) {
        let merge = self.history.merge_window();
        self.apply_finish_edit(Some((control_id, merge)), edit);
    }

    fn apply_finish_edit(
        &mut self,
        merge: Option<(u8, Duration)>,
        edit: impl FnOnce(&mut FinishDraft),
    ) {
        let Some(ActiveDraft::Finish(mut draft)) = self.draft.take() else {
            return;
        };
        let previous = draft.state();
        draft.ink = self.brush.ink;
        edit(&mut draft);
        draft.record_step(previous, merge);
        draft.sync_prefs(&mut self.tool_prefs);
        draft.render(&mut self.document);
        self.draft = Some(ActiveDraft::Finish(draft));
    }

    pub fn reset_finish(&mut self) {
        let Some(ActiveDraft::Finish(mut draft)) = self.draft.take() else {
            return;
        };
        draft.reset(&mut self.document);
        draft.sync_prefs(&mut self.tool_prefs);
        self.draft = Some(ActiveDraft::Finish(draft));
    }

    pub fn cancel_finish(&mut self) {
        if !matches!(self.draft, Some(ActiveDraft::Finish(_))) {
            return;
        }
        self.cancel_drafts();
    }

    pub fn commit_finish(&mut self) {
        if !matches!(self.draft, Some(ActiveDraft::Finish(_))) {
            return;
        }
        let _ = self.commit_drafts();
    }
}

fn map_tiles(
    original: &BTreeMap<TileKey, Tile>,
    selection: Option<&Selection>,
    f: impl Fn([u8; 4]) -> [u8; 4],
) -> BTreeMap<TileKey, Tile> {
    let mut out = BTreeMap::new();
    for (&key, tile) in original {
        let rect = key.rect();
        if let Some(sel) = selection {
            let overlap = rect.intersect(sel.bounds);
            if overlap.area() == 0. {
                out.insert(key, tile.clone());
                continue;
            }
            let mut next = tile.clone();
            let poly = sel.polygon().is_some();
            for y in overlap.y0 as i32..overlap.y1 as i32 {
                let (_, start) = TileKey::address(overlap.x0 as i32, y);
                let span = &mut next.edit()[start..start + overlap.width() as usize * 4];
                for (i, pixel) in span.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    if pixel[3] == 0 {
                        continue;
                    }
                    if poly && !sel.contains(overlap.x0 as i32 + i as i32, y) {
                        continue;
                    }
                    *pixel = f(*pixel);
                }
            }
            next.compact();
            if !next.is_blank() {
                out.insert(key, next);
            }
        } else {
            let mut next = match tile {
                Tile::Solid(color) if color[3] == 0 => continue,
                Tile::Solid(color) => Tile::Solid(f(*color)),
                Tile::Pixels(data) => {
                    let mut bytes = Vec::with_capacity(data.len());
                    for &pixel in data.as_chunks::<4>().0 {
                        if pixel[3] == 0 {
                            bytes.extend_from_slice(&[0; 4]);
                        } else {
                            bytes.extend_from_slice(&f(pixel));
                        }
                    }
                    Tile::Pixels(Arc::new(bytes))
                }
            };
            next.compact();
            if !next.is_blank() {
                out.insert(key, next);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::document::Document;

    use super::*;

    #[test]
    fn finish_hsv_curve_blur_and_gradient_preview_commit_and_cancel() {
        let mut s = Session::new(Document::new("Finish".into(), 64, 64).unwrap());
        let id = s.active();
        let mut tile = Tile::default();
        let red = [220, 60, 60, 255];
        for y in 20..30 {
            for x in 20..30 {
                let (_, off) = TileKey::address(x, y);
                tile.edit()[off..off + 4].copy_from_slice(&red);
            }
        }
        s.document
            .layer_mut(id)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        s.begin_finish().unwrap();
        s.update_finish(|d| {
            d.mode = FinishMode::Color;
            d.hsv.hue = 120;
        });
        let shifted = s.current_layer().pixel(25, 25).unwrap();
        assert!(
            shifted[1] > 180 && shifted[0] < 100,
            "expected green: {shifted:?}"
        );
        s.cancel_finish();
        assert_eq!(s.current_layer().pixel(25, 25), Some(red));
        assert!(s.past().next().is_none());

        s.begin_finish().unwrap();
        s.update_finish(|d| {
            d.mode = FinishMode::Blur;
            d.blur_radius = 4;
        });
        assert!(s.current_layer().pixel(19, 25).unwrap_or_default()[3] > 0);
        s.commit_finish();
        assert_eq!(s.past().next(), Some("Gaussian blur"));
        s.undo();
        assert_eq!(s.current_layer().pixel(19, 25).unwrap_or_default()[3], 0);

        s.begin_finish().unwrap();
        s.update_finish(|d| {
            d.mode = FinishMode::Gradient;
            d.gradient.preset = GradientPreset::Moonlight;
        });
        let moon = s.current_layer().pixel(25, 25).unwrap();
        assert!(
            moon[2] > moon[0],
            "moonlight gradient should be cool blue: {moon:?}"
        );
        s.commit_finish();
        assert_eq!(s.past().next(), Some("Gradient map"));
    }

    #[test]
    fn finish_edits_and_reset_undo_redo_in_place_and_remember_tab() {
        let mut s = Session::new(Document::new("FinishUndo".into(), 64, 64).unwrap());
        let id = s.active();
        let mut tile = Tile::default();
        let (_, off) = TileKey::address(20, 20);
        tile.edit()[off..off + 4].copy_from_slice(&[220, 60, 60, 255]);
        s.document
            .layer_mut(id)
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        s.begin_finish().unwrap();
        s.update_finish(|d| d.hsv.hue = 90);
        s.update_finish(|d| d.hsv.saturation = 40);
        assert_eq!(s.finish_draft().unwrap().hsv.saturation, 40);

        // Undo steps back saturation without leaving Finish.
        s.undo();
        assert!(s.finish_draft().is_some());
        assert_eq!(s.finish_draft().unwrap().hsv.hue, 90);
        assert_eq!(s.finish_draft().unwrap().hsv.saturation, 0);

        // Redo brings saturation back.
        s.redo();
        assert_eq!(s.finish_draft().unwrap().hsv.saturation, 40);

        // Reset is undoable.
        s.reset_finish();
        assert!(s.finish_draft().unwrap().is_neutral());
        s.undo();
        assert_eq!(s.finish_draft().unwrap().hsv.hue, 90);
        assert_eq!(s.finish_draft().unwrap().hsv.saturation, 40);

        // Re-opening Finish remembers the last selected tab and gradient preset.
        s.update_finish(|d| {
            d.mode = FinishMode::Curve;
            d.gradient.preset = GradientPreset::Sakura;
        });
        s.cancel_finish();
        s.begin_finish().unwrap();
        assert_eq!(s.finish_draft().unwrap().mode, FinishMode::Curve);
        assert_eq!(
            s.finish_draft().unwrap().gradient.preset,
            GradientPreset::Sakura
        );
        assert!(s.finish_draft().unwrap().is_neutral());
    }
}
