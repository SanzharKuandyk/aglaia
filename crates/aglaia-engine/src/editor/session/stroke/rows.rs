//! Apply coverage rows to sparse tiles. The original tile is captured once for undo.
use std::collections::BTreeMap;

use crate::{
    brush::{Brush, DualBlend, Tip},
    document::{EDGE, Layer, MAX_TILES, TileKey},
    editor::Selection,
};

use super::super::history::Patch;
use super::{
    CoveragePool, graphite,
    pixels::{mix_rgb, paint_pixel},
    wet::smudge_pixel,
};

/// Trim a scanline row against the rectangular selection bounds, returning
/// the clipped starting `x` and sub-slice when any pixel remains inside.
fn clip_row<'a, T>(
    y: i32,
    x: i32,
    values: &'a [T],
    clip: &Option<Selection>,
) -> Option<(i32, &'a [T])> {
    let Some(bounds) = clip.as_ref().map(|s| s.bounds) else {
        return Some((x, values));
    };
    if y < bounds.y0 as i32 || y >= bounds.y1 as i32 {
        return None;
    }
    let end = (x + values.len() as i32).min(bounds.x1 as i32);
    let left = x.max(bounds.x0 as i32);
    if left >= end {
        return None;
    }
    Some((left, &values[(left - x) as usize..(end - x) as usize]))
}

pub(super) struct RowPainter<'a> {
    pub brush: Brush,
    pub secondary_ink: [u8; 4],
    pub alpha_locked: bool,
    pub erasing: bool,
    pub is_wet: bool,
    pub is_blender: bool,
    pub is_flow: bool,
    pub full: bool,
    pub clip: &'a Option<Selection>,
    pub before: &'a mut Patch,
    pub coverage: &'a mut BTreeMap<TileKey, Vec<u8>>,
    pub dual_mix: &'a mut BTreeMap<TileKey, Vec<u8>>,
    pub pool: &'a mut CoveragePool,
    pub tile_count: &'a mut usize,
}

impl RowPainter<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn single(
        &mut self,
        layer: &mut Layer,
        y: i32,
        x: i32,
        values: &[u8],
        row_ink: [u8; 4],
        row_pickup: Option<[f64; 4]>,
        ceiling: u8,
    ) {
        let Some((mut x, mut values)) = clip_row(y, x, values, self.clip) else {
            return;
        };
        while !values.is_empty() && !self.full {
            let (key, start) = TileKey::address(x, y);
            let n = values
                .len()
                .min((EDGE as i32 - x.rem_euclid(EDGE as i32)) as usize);
            let (span, rest) = values.split_at(n);
            let mut selected = [0; EDGE as usize];
            let span = if let Some(clip) = self.clip.as_ref().filter(|s| s.polygon().is_some()) {
                for (i, &alpha) in span.iter().enumerate() {
                    if clip.contains(x + i as i32, y) {
                        selected[i] = alpha
                    }
                }
                &selected[..n]
            } else {
                span
            };
            values = rest;
            x += n as i32;
            if span.iter().all(|a| *a == 0) {
                continue;
            }
            if self.is_wet {
                self.paint_wet(layer, key, start, n, span, row_ink, row_pickup);
            } else {
                self.paint_dry_or_flow(layer, key, start, n, span, row_ink, ceiling);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_wet(
        &mut self,
        layer: &mut Layer,
        key: TileKey,
        start: usize,
        n: usize,
        span: &[u8],
        row_ink: [u8; 4],
        row_pickup: Option<[f64; 4]>,
    ) {
        let old = layer.raster().get(&key);
        if old.is_none() {
            if self.is_blender && row_pickup.is_none_or(|p| p[3] <= 1e-3) {
                return;
            }
            if *self.tile_count >= MAX_TILES {
                self.full = true;
                return;
            }
            *self.tile_count += 1;
        }
        self.before.entry(key).or_insert_with(|| old.cloned());
        let track_coverage =
            (self.brush.edge_pool > 0 || self.brush.tip.directional()) && !self.is_blender;
        let mask = track_coverage.then(|| {
            let buf = self.coverage.entry(key).or_insert_with(|| self.pool.take());
            &mut buf[start / 4..start / 4 + n]
        });
        let tile = layer.raster_mut().entry(key).or_default();
        let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
        let flow_u = (u32::from(self.brush.flow) * 256 + 50) / 100;
        if let Some(mask) = mask {
            for (i, (&a, m)) in span.iter().zip(mask.iter_mut()).enumerate() {
                if a == 0 {
                    continue;
                }
                let eff = ((u32::from(a) * flow_u + 128) >> 8).max(1) as u8;
                *m = (*m).max(eff);
                pixels[i] = paint_pixel(
                    [row_ink[0], row_ink[1], row_ink[2], eff],
                    pixels[i],
                    self.alpha_locked,
                );
            }
        } else if self.is_blender {
            let pickup = row_pickup.map_or([0.; 4], |p| {
                [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]
            });
            let flow_inv = (f32::from(self.brush.flow) / 100.) * (1. / 255.);
            for (i, &a) in span.iter().enumerate() {
                if a == 0 {
                    continue;
                }
                pixels[i] = smudge_pixel(
                    pickup,
                    pixels[i],
                    f32::from(a) * flow_inv,
                    self.alpha_locked,
                );
            }
        } else {
            for (i, &a) in span.iter().enumerate() {
                if a == 0 {
                    continue;
                }
                let eff = ((u32::from(a) * flow_u + 128) >> 8).max(1) as u8;
                pixels[i] = paint_pixel(
                    [row_ink[0], row_ink[1], row_ink[2], eff],
                    pixels[i],
                    self.alpha_locked,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_dry_or_flow(
        &mut self,
        layer: &mut Layer,
        key: TileKey,
        start: usize,
        n: usize,
        span: &[u8],
        row_ink: [u8; 4],
        ceiling: u8,
    ) {
        let old = layer.raster().get(&key);
        if old.is_none() && (self.erasing || self.alpha_locked) {
            return;
        }
        let mask = self.coverage.entry(key).or_insert_with(|| self.pool.take());
        let mask = &mut mask[start / 4..start / 4 + n];
        if !self.is_flow && mask.iter().zip(span).all(|(m, a)| m >= a) {
            return;
        }
        if old.is_none() {
            if *self.tile_count >= MAX_TILES {
                self.full = true;
                return;
            }
            *self.tile_count += 1;
        }
        let original = self.before.entry(key).or_insert_with(|| old.cloned());
        let tile = layer.raster_mut().entry(key).or_default();
        let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
        let graphite_flow = self.is_flow && self.brush.tip == Tip::Pencil;
        for (i, (m, &a)) in mask.iter_mut().zip(span).enumerate() {
            if a == 0 {
                continue;
            }
            if self.is_flow && *m >= ceiling {
                continue;
            }
            let offset = start + i * 4;
            let original_pixel = || original.as_ref().map_or([0; 4], |t| t.pixel(offset));
            let graphite_dst = graphite_flow.then(original_pixel);
            let ceiling = if let Some(dst) = graphite_dst {
                graphite::ceiling(self.brush, a, ceiling, dst, row_ink, self.alpha_locked)
            } else {
                ceiling
            };
            let next_m = if self.is_flow {
                // Accumulate flow toward the current pressure ceiling without overshooting.
                if *m >= ceiling {
                    continue;
                }
                let step = ((u32::from(255 - *m) * u32::from(a) + 127) / 255) as u8;
                let combined = m.saturating_add(step.max(1)).min(ceiling);
                if combined <= *m {
                    continue;
                }
                combined
            } else {
                if a <= *m {
                    continue;
                }
                a
            };
            *m = next_m;
            let dst = graphite_dst.unwrap_or_else(original_pixel);
            pixels[i] = if self.erasing {
                let alpha = ((dst[3] as u32 * (255 - next_m as u32) + 127) / 255) as u8;
                if alpha == 0 {
                    [0; 4]
                } else {
                    [dst[0], dst[1], dst[2], alpha]
                }
            } else {
                paint_pixel(
                    [row_ink[0], row_ink[1], row_ink[2], next_m],
                    dst,
                    self.alpha_locked,
                )
            };
        }
    }

    pub(super) fn dual(&mut self, layer: &mut Layer, y: i32, x: i32, values: &[(u8, u8)]) {
        let Some((mut x, mut values)) = clip_row(y, x, values, self.clip) else {
            return;
        };
        let outline_union = self.brush.tip.spec().dual_blend == Some(DualBlend::Union);
        while !values.is_empty() && !self.full {
            let (key, start) = TileKey::address(x, y);
            let n = values
                .len()
                .min((EDGE as i32 - x.rem_euclid(EDGE as i32)) as usize);
            let (span, rest) = values.split_at(n);
            let poly = self.clip.as_ref().filter(|s| s.polygon().is_some());
            let base_x = x;
            values = rest;
            x += n as i32;
            if span.iter().all(|(a, _)| *a == 0) {
                continue;
            }
            let old = layer.raster().get(&key);
            if old.is_none() && self.alpha_locked {
                continue;
            }
            let mask = self.coverage.entry(key).or_insert_with(|| self.pool.take());
            let mask = &mut mask[start / 4..start / 4 + n];
            if !outline_union && mask.iter().zip(span).all(|(m, (a, _))| m >= a) {
                continue;
            }
            if old.is_none() {
                if *self.tile_count >= MAX_TILES {
                    self.full = true;
                    break;
                }
                *self.tile_count += 1;
            }
            let original = self.before.entry(key).or_insert_with(|| old.cloned());
            let tile = layer.raster_mut().entry(key).or_default();
            let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
            let fill = self.dual_mix.entry(key).or_insert_with(|| self.pool.take());
            let fill = &mut fill[start / 4..start / 4 + n];
            for (i, ((m, stored_mix), &(a, mix))) in
                mask.iter_mut().zip(fill.iter_mut()).zip(span).enumerate()
            {
                if a == 0 {
                    continue;
                }
                let (next_a, next_mix) = if outline_union {
                    let na = (*m).max(a);
                    let nm = (*stored_mix).max(mix);
                    if na == *m && nm == *stored_mix {
                        continue;
                    }
                    (na, nm)
                } else {
                    if a <= *m {
                        continue;
                    }
                    (a, mix)
                };
                if let Some(clip) = poly
                    && !clip.contains(base_x + i as i32, y)
                {
                    continue;
                }
                *m = next_a;
                *stored_mix = next_mix;
                let rgb = mix_rgb(self.brush.ink, self.secondary_ink, next_mix);
                let offset = start + i * 4;
                let dst = original.as_ref().map_or([0; 4], |t| t.pixel(offset));
                pixels[i] = paint_pixel([rgb[0], rgb[1], rgb[2], next_a], dst, self.alpha_locked);
            }
        }
    }
}
