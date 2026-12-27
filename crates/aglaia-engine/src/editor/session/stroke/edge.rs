//! Darken the outer stroke silhouette for pooled watercolor pigment.
use std::collections::BTreeMap;

use crate::document::{EDGE, Layer, TileKey};

const EDGE_POOL_DARKEN: f64 = 0.38;
const EDGE_POOL_ALPHA_BOOST: f64 = 0.36;

fn coverage_at(coverage: &BTreeMap<TileKey, Vec<u8>>, x: i32, y: i32) -> u8 {
    let (key, offset) = TileKey::address(x, y);
    coverage.get(&key).map_or(0, |buf| buf[offset / 4])
}

/// Darken and gently intensify pigment along the outer silhouette of a finished
/// stroke, producing a continuous watercolor edge without internal dab rings.
pub(super) fn apply_watercolor_edge(
    layer: &mut Layer,
    coverage: &BTreeMap<TileKey, Vec<u8>>,
    edge_pool: u8,
) {
    const OFFSETS: [(i32, i32); 8] = [
        (-2, 0),
        (2, 0),
        (0, -2),
        (0, 2),
        (-1, -1),
        (1, -1),
        (-1, 1),
        (1, 1),
    ];
    let strength = f64::from(edge_pool) / 100.;
    let alpha_locked = layer.alpha_locked;
    for (&key, mask) in coverage {
        let Some(tile) = layer.raster_mut().get_mut(&key) else {
            continue;
        };
        let origin_x = key.x * EDGE as i32;
        let origin_y = key.y * EDGE as i32;
        let pixels = tile.edit().as_chunks_mut::<4>().0;
        for ly in 0..EDGE as i32 {
            let row_base = ly as usize * EDGE as usize;
            let wy = origin_y + ly;
            for lx in 0..EDGE as i32 {
                let idx = row_base + lx as usize;
                let a = mask[idx];
                if a == 0 {
                    continue;
                }
                let wx = origin_x + lx;
                let mut min_nb = a;
                for (dx, dy) in OFFSETS {
                    let nx = lx + dx;
                    let ny = ly + dy;
                    let nb = if (0..EDGE as i32).contains(&nx) && (0..EDGE as i32).contains(&ny) {
                        mask[ny as usize * EDGE as usize + nx as usize]
                    } else {
                        coverage_at(coverage, wx + dx, wy + dy)
                    };
                    if nb < min_nb {
                        min_nb = nb;
                        if min_nb == 0 {
                            break;
                        }
                    }
                }
                let diff = a.saturating_sub(min_nb);
                if diff == 0 {
                    continue;
                }
                let rim = f64::from(diff) / 255.;
                let shade = (1. - EDGE_POOL_DARKEN * strength * rim).clamp(0.45, 1.);
                let px = &mut pixels[idx];
                if px[3] == 0 {
                    continue;
                }
                px[0] = (f64::from(px[0]) * shade).round().clamp(0., 255.) as u8;
                px[1] = (f64::from(px[1]) * shade).round().clamp(0., 255.) as u8;
                px[2] = (f64::from(px[2]) * shade).round().clamp(0., 255.) as u8;
                if !alpha_locked {
                    let boost = EDGE_POOL_ALPHA_BOOST * strength * rim * f64::from(255 - px[3]);
                    px[3] = (f64::from(px[3]) + boost).round().clamp(0., 255.) as u8;
                }
            }
        }
    }
}
