//! Premultiplied Gaussian blur approximated by three separable sliding-window
//! box passes. Reuses scratch buffers across live preview slider updates so
//! scrubbing radius allocates zero heap memory after the first frame.

use std::collections::BTreeMap;

use xilem::kurbo::Rect;

use crate::{
    document::{Tile, TileKey},
    editor::Selection,
};

const MAX_BLUR_PIXELS: usize = 8_388_608;
const GAUSSIAN_BOX_PASSES: usize = 3;

/// Persistent premultiplied work buffers owned by a live `FinishDraft`.
#[derive(Default)]
pub(super) struct BlurScratch {
    buf: Vec<[f32; 4]>,
    temp: Vec<[f32; 4]>,
}

impl BlurScratch {
    pub fn blur_tiles(
        &mut self,
        original: &BTreeMap<TileKey, Tile>,
        selection: Option<&Selection>,
        paint_bounds: Rect,
        radius: u8,
        available_tiles: usize,
        alpha_locked: bool,
    ) -> BTreeMap<TileKey, Tile> {
        let r = usize::from(radius);
        if r == 0 || original.is_empty() {
            return original.clone();
        }
        let mut union: Option<Rect> = None;
        for key in original.keys() {
            let rect = key.rect();
            union = Some(match union {
                Some(acc) => acc.union(rect),
                None => rect,
            });
        }
        let mut region = union.expect("non-empty tiles").inflate(r as f64, r as f64);
        if let Some(sel) = selection {
            region = region.intersect(sel.bounds);
        }
        region = region.intersect(paint_bounds).expand();
        let (w, h) = (region.width() as usize, region.height() as usize);
        let len = w.saturating_mul(h);
        if w == 0 || h == 0 || len > MAX_BLUR_PIXELS {
            return original.clone();
        }
        let (x0, y0) = (region.x0 as i32, region.y0 as i32);

        self.buf.clear();
        self.buf.resize(len, [0f32; 4]);
        self.temp.clear();
        self.temp.resize(len, [0f32; 4]);

        for (&key, tile) in original {
            let overlap = key.rect().intersect(region);
            if overlap.area() == 0. {
                continue;
            }
            for y in overlap.y0 as i32..overlap.y1 as i32 {
                let (_, start) = TileKey::address(overlap.x0 as i32, y);
                let row = (y - y0) as usize * w;
                for i in 0..overlap.width() as usize {
                    let p = tile.pixel(start + i * 4);
                    if p[3] != 0 {
                        let a = f32::from(p[3]) / 255.;
                        self.buf[row + (overlap.x0 as i32 - x0) as usize + i] = [
                            f32::from(p[0]) * a,
                            f32::from(p[1]) * a,
                            f32::from(p[2]) * a,
                            a * 255.,
                        ];
                    }
                }
            }
        }

        let pass_r = (r * 2 / GAUSSIAN_BOX_PASSES).max(1);
        for _ in 0..GAUSSIAN_BOX_PASSES {
            box_blur_h(&self.buf, &mut self.temp, w, h, pass_r);
            box_blur_v(&self.temp, &mut self.buf, w, h, pass_r);
        }

        let mut out = if selection.is_some() || alpha_locked {
            original.clone()
        } else {
            BTreeMap::new()
        };
        let (min_k, _) = TileKey::address(x0, y0);
        let (max_k, _) = TileKey::address(x0 + w as i32 - 1, y0 + h as i32 - 1);
        let poly = selection.filter(|s| s.polygon().is_some());
        for ty in min_k.y..=max_k.y {
            for tx in min_k.x..=max_k.x {
                let key = TileKey { x: tx, y: ty };
                let overlap = key.rect().intersect(region);
                if overlap.area() == 0. {
                    continue;
                }
                if alpha_locked && !original.contains_key(&key) {
                    continue;
                }
                if !out.contains_key(&key) && out.len() >= available_tiles {
                    continue;
                }
                let mut tile = out.get(&key).cloned().unwrap_or_default();
                let mut any = false;
                for y in overlap.y0 as i32..overlap.y1 as i32 {
                    let (_, start) = TileKey::address(overlap.x0 as i32, y);
                    let span = &mut tile.edit()[start..start + overlap.width() as usize * 4];
                    let row = (y - y0) as usize * w + (overlap.x0 as i32 - x0) as usize;
                    for (i, dst) in span.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        if poly.is_some_and(|s| !s.contains(overlap.x0 as i32 + i as i32, y)) {
                            continue;
                        }
                        if alpha_locked && dst[3] == 0 {
                            continue;
                        }
                        let c = self.buf[row + i];
                        let a = c[3].round().clamp(0., 255.) as u8;
                        if a == 0 {
                            if !alpha_locked {
                                *dst = [0; 4];
                            }
                        } else {
                            let inv = 255. / c[3].max(1e-3);
                            let out_a = if alpha_locked { dst[3] } else { a };
                            *dst = [
                                (c[0] * inv).round().clamp(0., 255.) as u8,
                                (c[1] * inv).round().clamp(0., 255.) as u8,
                                (c[2] * inv).round().clamp(0., 255.) as u8,
                                out_a,
                            ];
                            any = true;
                        }
                    }
                }
                tile.compact();
                if tile.is_blank() && !any {
                    out.remove(&key);
                } else if !tile.is_blank() {
                    out.insert(key, tile);
                }
            }
        }
        out
    }
}

fn box_blur_h(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, r: usize) {
    let inv = 1. / (2 * r + 1) as f32;
    let init_end = r.min(w - 1);
    for y in 0..h {
        let row = y * w;
        let mut sum = [0f32; 4];
        for i in 0..=init_end {
            let p = src[row + i];
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for x in 0..w {
            for c in 0..4 {
                dst[row + x][c] = sum[c] * inv;
            }
            let add_x = x + r + 1;
            if add_x < w {
                let p = src[row + add_x];
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
            if x >= r {
                let p = src[row + x - r];
                for c in 0..4 {
                    sum[c] -= p[c];
                }
            }
        }
    }
}

fn box_blur_v(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, r: usize) {
    let inv = 1. / (2 * r + 1) as f32;
    let init_end = r.min(h - 1);
    for x in 0..w {
        let mut sum = [0f32; 4];
        for i in 0..=init_end {
            let p = src[i * w + x];
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for y in 0..h {
            for c in 0..4 {
                dst[y * w + x][c] = sum[c] * inv;
            }
            let add_y = y + r + 1;
            if add_y < h {
                let p = src[add_y * w + x];
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
            if y >= r {
                let p = src[(y - r) * w + x];
                for c in 0..4 {
                    sum[c] -= p[c];
                }
            }
        }
    }
}
