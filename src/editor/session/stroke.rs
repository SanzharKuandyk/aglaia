use super::history::{Change, Patch};
use crate::editor::Selection;
use crate::{
    brush::{Brush, Sample, over},
    document::{Document, EDGE, LayerId, MAX_TILES, TILE_BYTES, TileKey},
};
use std::collections::BTreeMap;

pub(super) fn paint_pixel(ink: [u8; 4], dst: [u8; 4], alpha_locked: bool) -> [u8; 4] {
    if !alpha_locked {
        return over(ink, dst);
    }
    let [r, g, b, alpha] = dst;
    if alpha == 0 {
        return dst;
    }
    let mut result = over(ink, [r, g, b, 255]);
    result[3] = alpha;
    result
}

pub(super) struct Stroke {
    layer: LayerId,
    brush: Brush,
    last: Option<Sample>,
    before: Patch,
    coverage: BTreeMap<TileKey, Vec<u8>>,
    tile_count: usize,
    clip: Option<Selection>,
}

impl Stroke {
    pub fn new(layer: LayerId, brush: Brush, tile_count: usize, clip: Option<Selection>) -> Self {
        Self {
            layer,
            brush,
            last: None,
            before: Patch::new(),
            coverage: BTreeMap::new(),
            tile_count,
            clip,
        }
    }
    pub fn disconnect(&mut self) {
        self.last = None
    }

    pub fn paint(&mut self, doc: &mut Document, to: Sample) -> Result<(), &'static str> {
        // The comb has no orientation until it moves. A stationary pen-up
        // must not add a horizontal fan to a vertical lock of hair.
        if self.brush.tip == crate::brush::Tip::Rake
            && self.last.is_none_or(|last| last.position == to.position)
        {
            self.last = Some(to);
            return Ok(());
        }
        if self
            .last
            .is_some_and(|last| last.position.distance(to.position) > 32_768.)
        {
            return Err("Stroke segment too long. Zoom in and retry.");
        }
        let bounds = doc.paint_bounds();
        let layer = doc.layer_mut(self.layer);
        let alpha_locked = layer.alpha_locked;
        let ink = self.brush.ink;
        if alpha_locked && ink[3] == 0 {
            return Ok(());
        }
        let mut full = false;
        self.brush.spans(
            self.last.unwrap_or(to),
            to,
            bounds,
            |y, mut x, mut values| {
                if let Some(clip) = self.clip.as_ref().map(|s| s.bounds) {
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
                while !values.is_empty() && !full {
                    let (key, start) = TileKey::address(x, y);
                    let n = values
                        .len()
                        .min((EDGE as i32 - x.rem_euclid(EDGE as i32)) as usize);
                    let (span, rest) = values.split_at(n);
                    let mut selected = [0; EDGE as usize];
                    let span =
                        if let Some(clip) = self.clip.as_ref().filter(|s| s.polygon().is_some()) {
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
                    if old.is_none() && (ink[3] == 0 || alpha_locked) {
                        continue;
                    }
                    let mask = self
                        .coverage
                        .entry(key)
                        .or_insert_with(|| vec![0; TILE_BYTES / 4]);
                    let mask = &mut mask[start / 4..start / 4 + n];
                    if mask.iter().zip(span).all(|(m, a)| m >= a) {
                        continue;
                    }
                    if old.is_none() {
                        if self.tile_count >= MAX_TILES {
                            full = true;
                            break;
                        }
                        self.tile_count += 1;
                    }
                    // Recompute from the original pixel. Overlapping dabs of one stroke
                    // must never exceed the user's chosen opacity.
                    let original = self.before.entry(key).or_insert_with(|| old.cloned());
                    let tile = layer.raster_mut().entry(key).or_default();
                    let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
                    for (i, (m, &a)) in mask.iter_mut().zip(span).enumerate() {
                        if a <= *m {
                            continue;
                        }
                        *m = a;
                        let offset = start + i * 4;
                        let dst = original.as_ref().map_or([0; 4], |t| t.pixel(offset));
                        pixels[i] = if ink[3] == 0 {
                            let alpha = ((dst[3] as u32 * (255 - a as u32) + 127) / 255) as u8;
                            if alpha == 0 {
                                [0; 4]
                            } else {
                                [dst[0], dst[1], dst[2], alpha]
                            }
                        } else {
                            paint_pixel([ink[0], ink[1], ink[2], a], dst, alpha_locked)
                        };
                    }
                }
            },
        );
        self.last = Some(to);
        if full {
            Err("Tile limit reached. Stroke reverted.")
        } else {
            Ok(())
        }
    }

    pub fn finish(mut self, doc: &mut Document) -> Option<Change> {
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
        (!self.before.is_empty()).then_some(Change::Pixels(self.layer, self.before))
    }
    pub fn rollback(self, doc: &mut Document, active: &mut LayerId) {
        Change::Pixels(self.layer, self.before).exchange(doc, active)
    }
}

#[test]
fn alpha_locked_strokes_recolor_without_expanding_or_erasing() {
    use crate::document::Tile;

    let mut doc = Document::new("Study".into(), 256, 256).unwrap();
    let id = doc.layers[0].id;
    let (key, offset) = TileKey::address(127, 64);
    let mut tile = Tile::default();
    let original = [20, 40, 60, 90];
    tile.edit()[offset..offset + 4].copy_from_slice(&original);
    doc.layers[0].raster_mut().insert(key, tile);
    doc.layers[0].alpha_locked = true;

    let point = Sample {
        position: (127.5, 64.5).into(),
        pressure: 1.,
    };
    let mut brush = Brush {
        ink: [220, 140, 60, 255],
        ..Brush::default()
    };
    let mut stroke = Stroke::new(id, brush, doc.tile_count(), None);
    stroke.paint(&mut doc, point).unwrap();
    assert!(stroke.finish(&mut doc).is_some());
    let painted = [220, 140, 60, 90];
    assert_eq!(doc.layers[0].pixel(127, 64), Some(painted));
    assert_eq!(doc.layers[0].pixel(126, 64), Some([0; 4]));
    assert_eq!(doc.tile_count(), 1);

    brush.ink = [0; 4];
    let mut eraser = Stroke::new(id, brush, doc.tile_count(), None);
    eraser.paint(&mut doc, point).unwrap();
    assert!(eraser.finish(&mut doc).is_none());
    assert_eq!(doc.layers[0].pixel(127, 64), Some(painted));
}
