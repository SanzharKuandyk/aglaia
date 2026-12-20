//! Reuse per-tile coverage buffers across strokes.
use std::collections::BTreeMap;

use crate::document::{TILE_BYTES, TileKey};

const MAX_POOLED_COVERAGE_TILES: usize = 32;

/// Bounded cache of cleared per-tile coverage buffers.
#[derive(Default)]
pub(in crate::editor::session) struct CoveragePool(Vec<Vec<u8>>);

impl CoveragePool {
    pub(super) fn take(&mut self) -> Vec<u8> {
        if let Some(mut buf) = self.0.pop() {
            buf.fill(0);
            buf
        } else {
            vec![0; TILE_BYTES / 4]
        }
    }

    pub(super) fn recycle(&mut self, map: BTreeMap<TileKey, Vec<u8>>) {
        for (_, buf) in map {
            if self.0.len() >= MAX_POOLED_COVERAGE_TILES {
                break;
            }
            self.0.push(buf);
        }
    }
}
