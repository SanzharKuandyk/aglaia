//! Live-preview finishing adjustments on the active raster layer:
//! Hue/Saturation/Lightness, Tone Curve, Gaussian Blur and Gradient Map.
//! Previews read from an Arc-shared snapshot and commit one undoable patch.

use std::{collections::BTreeMap, sync::Arc};

use crate::{
    document::{LayerId, MAX_TILES, Tile, TileKey},
    editor::Selection,
};

use super::{
    Session,
    history::{Change, Patch},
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
}

impl FinishDraft {
    pub fn reset_active(&mut self) {
        match self.mode {
            FinishMode::Color => self.hsv = HsvParams::default(),
            FinishMode::Curve => self.curve = CurveParams::default(),
            FinishMode::Blur => self.blur_radius = 0,
            FinishMode::Gradient => self.gradient = GradientParams::default(),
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
}

impl Session {
    pub fn finish_draft(&self) -> Option<&FinishDraft> {
        self.finish.as_ref()
    }

    pub fn begin_finish(&mut self) -> Result<(), &'static str> {
        if self.finish.is_some() {
            return Ok(());
        }
        if self.liquify.is_some() {
            self.cancel_liquify();
        }
        if self.floating.is_some() {
            self.commit_transform()?;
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
        self.finish = Some(FinishDraft {
            layer: self.active,
            mode: FinishMode::Color,
            hsv: HsvParams::default(),
            curve: CurveParams::default(),
            blur_radius: 0,
            gradient: GradientParams::default(),
            ink: self.brush.ink,
            original: layer.raster().clone(),
            selection: self.selection.clone(),
            blur_scratch: BlurScratch::default(),
        });
        Ok(())
    }

    pub fn update_finish(&mut self, edit: impl FnOnce(&mut FinishDraft)) {
        let Some(mut draft) = self.finish.take() else {
            return;
        };
        draft.ink = self.brush.ink;
        edit(&mut draft);
        self.render_finish(&mut draft);
        self.finish = Some(draft);
    }

    pub fn cancel_finish(&mut self) {
        let Some(draft) = self.finish.take() else {
            return;
        };
        if let Some(layer) = self
            .document
            .layers
            .iter_mut()
            .find(|l| l.id == draft.layer)
        {
            *layer.raster_mut() = draft.original;
            layer.content_epoch += 1;
        }
    }

    pub fn commit_finish(&mut self) {
        let Some(draft) = self.finish.take() else {
            return;
        };
        let label = draft.mode.label();
        let Some(layer) = self
            .document
            .layers
            .iter_mut()
            .find(|l| l.id == draft.layer)
        else {
            return;
        };
        let mut before = Patch::new();
        for (key, old_tile) in &draft.original {
            if layer.raster().get(key) != Some(old_tile) {
                before.insert(*key, Some(old_tile.clone()));
            }
        }
        for key in layer.raster().keys() {
            if !draft.original.contains_key(key) {
                before.insert(*key, None);
            }
        }
        if !before.is_empty() {
            layer.content_epoch += 1;
            self.history
                .record(label, Change::Pixels(draft.layer, before), &self.document);
        }
    }

    fn render_finish(&mut self, draft: &mut FinishDraft) {
        let paint_bounds = self.document.paint_bounds();
        let available = MAX_TILES
            .saturating_sub(self.document.tile_count())
            .saturating_add(
                self.document
                    .layer(draft.layer)
                    .map_or(0, |l| l.tile_count()),
            );
        let next_tiles = if draft.is_neutral() {
            draft.original.clone()
        } else {
            match draft.mode {
                FinishMode::Color => map_tiles(&draft.original, draft.selection.as_ref(), |p| {
                    apply_hsv(p, draft.hsv)
                }),
                FinishMode::Curve => {
                    let (rl, gl, bl) = draft.curve.luts();
                    map_tiles(&draft.original, draft.selection.as_ref(), |p| {
                        [
                            rl[p[0] as usize],
                            gl[p[1] as usize],
                            bl[p[2] as usize],
                            p[3],
                        ]
                    })
                }
                FinishMode::Gradient => {
                    let lut = gradient_lut(draft.gradient.preset.stops(draft.ink));
                    let strength = u32::from(draft.gradient.strength);
                    map_tiles(&draft.original, draft.selection.as_ref(), |p| {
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
                FinishMode::Blur => draft.blur_scratch.blur_tiles(
                    &draft.original,
                    draft.selection.as_ref(),
                    paint_bounds,
                    draft.blur_radius,
                    available,
                    self.document
                        .layer(draft.layer)
                        .is_some_and(|l| l.alpha_locked),
                ),
            }
        };
        if let Some(layer) = self
            .document
            .layers
            .iter_mut()
            .find(|l| l.id == draft.layer)
        {
            *layer.raster_mut() = next_tiles;
            layer.content_epoch += 1;
        }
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
}
