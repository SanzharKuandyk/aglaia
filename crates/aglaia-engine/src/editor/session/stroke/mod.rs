//! A live stroke owns its reversible tile edits and temporary coverage masks.
use std::collections::BTreeMap;

use crate::{
    brush::{Brush, Ribbon, Sample, StampStream, Tip},
    document::{Document, LayerId, TileKey},
    editor::Selection,
};

use super::history::{Change, Patch};

mod edge;
mod graphite;
mod paint;
mod pixels;
mod pool;
mod rows;
#[cfg(test)]
mod tests;
mod wet;

use edge::apply_watercolor_edge;
pub(super) use pixels::{mix_rgb, paint_pixel};
pub(super) use pool::CoveragePool;

pub(super) struct Stroke {
    layer: LayerId,
    brush: Brush,
    secondary_ink: [u8; 4],
    last: Option<Sample>,
    stamps: StampStream,
    pickup: Option<[f64; 4]>,
    ribbon: Ribbon,
    before: Patch,
    coverage: BTreeMap<TileKey, Vec<u8>>,
    dual_mix: BTreeMap<TileKey, Vec<u8>>,
    pool: CoveragePool,
    tile_count: usize,
    clip: Option<Selection>,
}

impl Stroke {
    pub fn new(layer: LayerId, brush: Brush, tile_count: usize, clip: Option<Selection>) -> Self {
        Self::with_pool(layer, brush, tile_count, clip, CoveragePool::default())
    }

    pub fn with_pool(
        layer: LayerId,
        brush: Brush,
        tile_count: usize,
        clip: Option<Selection>,
        pool: CoveragePool,
    ) -> Self {
        Self {
            layer,
            brush,
            secondary_ink: [255; 4],
            last: None,
            stamps: StampStream::default(),
            pickup: None,
            ribbon: Default::default(),
            before: Patch::new(),
            coverage: BTreeMap::new(),
            dual_mix: BTreeMap::new(),
            pool,
            tile_count,
            clip,
        }
    }

    pub fn with_secondary(mut self, secondary_ink: [u8; 4]) -> Self {
        self.secondary_ink = secondary_ink;
        self
    }

    pub fn disconnect(&mut self) {
        self.ribbon.disconnect();
        self.last = None;
        self.stamps.disconnect();
    }

    pub fn prepare_release(&mut self, to: Sample) {
        // A tap has no direction. Deposit a small round mark at the pen tip.
        if self.ribbon.is_tap()
            && self
                .last
                .is_some_and(|p| p.position.distance(to.position) < 0.001)
        {
            self.brush.tip = Tip::Round;
            self.brush.diameter = self.brush.diameter.div_ceil(3);
            self.last = None;
        }
    }

    pub fn finish(self, doc: &mut Document) -> Option<Change> {
        let mut discard = CoveragePool::default();
        self.finish_with_pool(doc, &mut discard)
    }

    pub fn finish_with_pool(
        mut self,
        doc: &mut Document,
        recycle_to: &mut CoveragePool,
    ) -> Option<Change> {
        if let Some(tail) = self.ribbon.tail(self.brush, doc.paint_bounds()) {
            // Restore only the end of this stroke. Re-evaluate intersecting fibers
            // together so a taper cannot erase the crossing below it.
            let layer = doc.layer_mut(self.layer);
            let lock = layer.alpha_locked;
            let [r, g, b, _] = self.brush.ink;
            for (&key, original) in &self.before {
                let rect = key.rect().intersect(tail.area);
                if rect.area() == 0. {
                    continue;
                }
                let Some(tile) = layer.raster_mut().get_mut(&key) else {
                    continue;
                };
                let Some(coverage) = self.coverage.get_mut(&key) else {
                    continue;
                };
                let pixels = tile.edit();
                let old_mix_tile = self.dual_mix.get(&key);
                for y in rect.y0 as i32..rect.y1 as i32 {
                    for x in rect.x0 as i32..rect.x1 as i32 {
                        let (_, index) = TileKey::address(x, y);
                        let old = coverage[index / 4];
                        if old == 0 {
                            continue;
                        }
                        let a = tail.coverage(x, y);
                        let tail_mix = tail.color_mix(x, y);
                        let mix_changed = old_mix_tile
                            .zip(tail_mix)
                            .is_some_and(|(m, next)| next != m[index / 4]);
                        if a >= old && !mix_changed {
                            continue;
                        }
                        coverage[index / 4] = a;
                        let dst = original.as_ref().map_or([0; 4], |t| t.pixel(index));
                        let color = if a == 0 {
                            dst
                        } else if let Some(mix) = tail_mix {
                            let rgb = mix_rgb(self.brush.ink, self.secondary_ink, mix);
                            paint_pixel([rgb[0], rgb[1], rgb[2], a], dst, lock)
                        } else {
                            paint_pixel([r, g, b, a], dst, lock)
                        };
                        pixels[index..index + 4].copy_from_slice(&color);
                    }
                }
            }
        }
        if self.brush.edge_pool > 0 && self.brush.ink[3] != 0 && !self.coverage.is_empty() {
            apply_watercolor_edge(
                doc.layer_mut(self.layer),
                &self.coverage,
                self.brush.edge_pool,
            );
        }
        let tiles = doc.layer_mut(self.layer).raster_mut();
        self.before.retain(|key, before| {
            if let Some(tile) = tiles.get_mut(key) {
                tile.compact();
            }
            if tiles.get(key).is_some_and(|t| t.is_blank()) {
                tiles.remove(key);
            }
            tiles.get(key) != before.as_ref()
        });
        let mut pool = self.pool;
        pool.recycle(self.coverage);
        pool.recycle(self.dual_mix);
        *recycle_to = pool;
        if self.before.is_empty() {
            return None;
        }
        // Live strokes have already written the pixels, bypassing Change::exchange.
        doc.layer_mut(self.layer).content_epoch += 1;
        Some(Change::Pixels(self.layer, self.before))
    }

    pub fn rollback(self, doc: &mut Document, active: &mut LayerId) {
        let mut discard = CoveragePool::default();
        self.rollback_with_pool(doc, active, &mut discard);
    }

    pub fn rollback_with_pool(
        self,
        doc: &mut Document,
        active: &mut LayerId,
        recycle_to: &mut CoveragePool,
    ) {
        let mut pool = self.pool;
        pool.recycle(self.coverage);
        pool.recycle(self.dual_mix);
        *recycle_to = pool;
        Change::Pixels(self.layer, self.before).exchange(doc, active)
    }
}
