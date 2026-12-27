//! Apply coverage rows to sparse tiles. The original tile is captured once for undo.
use std::collections::BTreeMap;

use crate::{
    brush::{Brush, Tip},
    document::{EDGE, Layer, MAX_TILES, TileKey},
    editor::Selection,
};

use super::super::history::Patch;
use super::{
    CoveragePool, graphite,
    pixels::{mix_rgb, paint_pixel},
    wet::smudge_pixel,
};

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
        mut x: i32,
        mut values: &[u8],
        row_ink: [u8; 4],
        row_pickup: Option<[f64; 4]>,
        ceiling: u8,
    ) {
        let brush = self.brush;
        let alpha_locked = self.alpha_locked;
        let erasing = self.erasing;
        let is_flow = self.is_flow;
        let is_wet = self.is_wet;
        let is_blender = self.is_blender;
        let clip_ref = self.clip;
        let before = &mut *self.before;
        let coverage = &mut *self.coverage;
        let pool = &mut *self.pool;
        let tile_count = &mut *self.tile_count;
        if let Some(clip) = clip_ref.as_ref().map(|s| s.bounds) {
            if y < clip.y0 as i32 || y >= clip.y1 as i32 {
                return;
            }
            let end = (x + values.len() as i32).min(clip.x1 as i32);
            let left = x.max(clip.x0 as i32);
            if left >= end {
                return;
            }
            values = &values[(left - x) as usize..(end - x) as usize];
            x = left;
        }
        while !values.is_empty() && !self.full {
            let (key, start) = TileKey::address(x, y);
            let n = values
                .len()
                .min((EDGE as i32 - x.rem_euclid(EDGE as i32)) as usize);
            let (span, rest) = values.split_at(n);
            let mut selected = [0; EDGE as usize];
            let span = if let Some(clip) = clip_ref.as_ref().filter(|s| s.polygon().is_some()) {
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
            let old = layer.raster().get(&key);
            if old.is_none() && (erasing || alpha_locked) {
                continue;
            }
            if is_wet {
                if old.is_none() {
                    if is_blender && row_pickup.is_none_or(|p| p[3] <= 1e-3) {
                        continue;
                    }
                    if *tile_count >= MAX_TILES {
                        self.full = true;
                        break;
                    }
                    *tile_count += 1;
                }
                before.entry(key).or_insert_with(|| old.cloned());
                let track_coverage =
                    (brush.edge_pool > 0 || brush.tip.directional()) && !is_blender;
                let mask = track_coverage.then(|| {
                    let buf = coverage.entry(key).or_insert_with(|| pool.take());
                    &mut buf[start / 4..start / 4 + n]
                });
                let tile = layer.raster_mut().entry(key).or_default();
                let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
                let flow_u = (u32::from(brush.flow) * 256 + 50) / 100;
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
                            alpha_locked,
                        );
                    }
                } else if is_blender {
                    let pickup = row_pickup.map_or([0.; 4], |p| {
                        [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]
                    });
                    let flow_inv = (f32::from(brush.flow) / 100.) * (1. / 255.);
                    for (i, &a) in span.iter().enumerate() {
                        if a == 0 {
                            continue;
                        }
                        pixels[i] =
                            smudge_pixel(pickup, pixels[i], f32::from(a) * flow_inv, alpha_locked);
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
                            alpha_locked,
                        );
                    }
                }
                continue;
            }

            let mask = coverage.entry(key).or_insert_with(|| pool.take());
            let mask = &mut mask[start / 4..start / 4 + n];
            if !is_flow && mask.iter().zip(span).all(|(m, a)| m >= a) {
                continue;
            }
            if old.is_none() {
                if *tile_count >= MAX_TILES {
                    self.full = true;
                    break;
                }
                *tile_count += 1;
            }
            let original = before.entry(key).or_insert_with(|| old.cloned());
            let tile = layer.raster_mut().entry(key).or_default();
            let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
            let graphite_flow = is_flow && brush.tip == Tip::Pencil;
            for (i, (m, &a)) in mask.iter_mut().zip(span).enumerate() {
                if a == 0 {
                    continue;
                }
                if is_flow && *m >= ceiling {
                    continue;
                }
                let offset = start + i * 4;
                let original_pixel = || original.as_ref().map_or([0; 4], |t| t.pixel(offset));
                let graphite_dst = graphite_flow.then(original_pixel);
                let ceiling = if let Some(dst) = graphite_dst {
                    graphite::ceiling(brush, a, ceiling, dst, row_ink, alpha_locked)
                } else {
                    ceiling
                };
                let next_m = if is_flow {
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
                pixels[i] = if erasing {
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
                        alpha_locked,
                    )
                };
            }
        }
    }

    pub(super) fn dual(&mut self, layer: &mut Layer, y: i32, mut x: i32, mut values: &[(u8, u8)]) {
        let brush = self.brush;
        let alpha_locked = self.alpha_locked;
        let secondary_ink = self.secondary_ink;
        let clip_ref = self.clip;
        let before = &mut *self.before;
        let coverage = &mut *self.coverage;
        let dual_mix = &mut *self.dual_mix;
        let pool = &mut *self.pool;
        let tile_count = &mut *self.tile_count;
        if let Some(clip) = clip_ref.as_ref().map(|s| s.bounds) {
            if y < clip.y0 as i32 || y >= clip.y1 as i32 {
                return;
            }
            let end = (x + values.len() as i32).min(clip.x1 as i32);
            let left = x.max(clip.x0 as i32);
            if left >= end {
                return;
            }
            values = &values[(left - x) as usize..(end - x) as usize];
            x = left;
        }
        while !values.is_empty() && !self.full {
            let (key, start) = TileKey::address(x, y);
            let n = values
                .len()
                .min((EDGE as i32 - x.rem_euclid(EDGE as i32)) as usize);
            let (span, rest) = values.split_at(n);
            let poly = clip_ref.as_ref().filter(|s| s.polygon().is_some());
            let base_x = x;
            values = rest;
            x += n as i32;
            if span.iter().all(|(a, _)| *a == 0) {
                continue;
            }
            let old = layer.raster().get(&key);
            if old.is_none() && alpha_locked {
                continue;
            }
            let mask = coverage.entry(key).or_insert_with(|| pool.take());
            let mask = &mut mask[start / 4..start / 4 + n];
            let outline_union = brush.tip == Tip::OutlineLock;
            if !outline_union && mask.iter().zip(span).all(|(m, (a, _))| m >= a) {
                continue;
            }
            if old.is_none() {
                if *tile_count >= MAX_TILES {
                    self.full = true;
                    break;
                }
                *tile_count += 1;
            }
            let original = before.entry(key).or_insert_with(|| old.cloned());
            let tile = layer.raster_mut().entry(key).or_default();
            let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
            if outline_union {
                let fill = dual_mix.entry(key).or_insert_with(|| pool.take());
                let fill = &mut fill[start / 4..start / 4 + n];
                for (i, ((m, fm), &(a, mix))) in
                    mask.iter_mut().zip(fill.iter_mut()).zip(span).enumerate()
                {
                    if a == 0 {
                        continue;
                    }
                    let next_a = (*m).max(a);
                    let next_mix = (*fm).max(mix);
                    if next_a == *m && next_mix == *fm {
                        continue;
                    }
                    if let Some(clip) = poly
                        && !clip.contains(base_x + i as i32, y)
                    {
                        continue;
                    }
                    *m = next_a;
                    *fm = next_mix;
                    let rgb = mix_rgb(brush.ink, secondary_ink, next_mix);
                    let offset = start + i * 4;
                    let dst = original.as_ref().map_or([0; 4], |t| t.pixel(offset));
                    pixels[i] = paint_pixel([rgb[0], rgb[1], rgb[2], next_a], dst, alpha_locked);
                }
            } else {
                let fill = dual_mix.entry(key).or_insert_with(|| pool.take());
                let fill = &mut fill[start / 4..start / 4 + n];
                for (i, ((m, stored_mix), &(a, mix))) in
                    mask.iter_mut().zip(fill).zip(span).enumerate()
                {
                    if a == 0 || a <= *m {
                        continue;
                    }
                    if let Some(clip) = poly
                        && !clip.contains(base_x + i as i32, y)
                    {
                        continue;
                    }
                    *m = a;
                    *stored_mix = mix;
                    let rgb = mix_rgb(brush.ink, secondary_ink, mix);
                    let offset = start + i * 4;
                    let dst = original.as_ref().map_or([0; 4], |t| t.pixel(offset));
                    pixels[i] = paint_pixel([rgb[0], rgb[1], rgb[2], a], dst, alpha_locked);
                }
            }
        }
    }
}
