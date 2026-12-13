use std::collections::BTreeMap;

use crate::{
    brush::{Brush, Neighbors, Ribbon, Sample, Tip, over},
    document::{Document, EDGE, LayerId, MAX_TILES, TILE_BYTES, TileKey},
    editor::{MAX_SEGMENT_PX, Selection},
};

use super::history::{Change, Patch};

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
    ribbon: Ribbon,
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
            ribbon: Default::default(),
            before: Patch::new(),
            coverage: BTreeMap::new(),
            tile_count,
            clip,
        }
    }

    pub fn disconnect(&mut self) {
        self.ribbon.disconnect();
        self.last = None
    }

    pub fn paint(&mut self, doc: &mut Document, to: Sample) -> Result<(), &'static str> {
        self.paint_sample(doc, to, Neighbors::Stream)
    }

    pub fn paint_sample(
        &mut self,
        doc: &mut Document,
        to: Sample,
        neighbors: Neighbors,
    ) -> Result<(), &'static str> {
        if self
            .last
            .is_some_and(|last| last.position.distance(to.position) > MAX_SEGMENT_PX)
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
        let mut emit = |y: i32, mut x: i32, mut values: &[u8]| {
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
                let span = if let Some(clip) = self.clip.as_ref().filter(|s| s.polygon().is_some())
                {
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
        };
        if self.brush.tip.directional() && ink[3] != 0 {
            self.ribbon.extend(self.brush, to, bounds, &mut emit)?;
        } else {
            if self
                .last
                .is_some_and(|last| last.position == to.position && last.pressure == to.pressure)
            {
                return Ok(());
            }
            self.brush
                .spans(self.last, to, neighbors, bounds, &mut emit);
        }
        self.last = Some(to);
        if full {
            Err("Tile limit reached. Stroke reverted.")
        } else {
            Ok(())
        }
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

    pub fn finish(mut self, doc: &mut Document) -> Option<Change> {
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
                let pixels = tile.edit();
                let coverage = &self.coverage[&key];
                for y in rect.y0 as i32..rect.y1 as i32 {
                    for x in rect.x0 as i32..rect.x1 as i32 {
                        let (_, index) = TileKey::address(x, y);
                        let old = coverage[index / 4];
                        if old == 0 {
                            continue;
                        }
                        let a = tail.coverage(x, y);
                        if a >= old {
                            continue;
                        }
                        let dst = original.as_ref().map_or([0; 4], |t| t.pixel(index));
                        let color = if a == 0 {
                            dst
                        } else {
                            paint_pixel([r, g, b, a], dst, lock)
                        };
                        pixels[index..index + 4].copy_from_slice(&color);
                    }
                }
            }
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
        if self.before.is_empty() {
            return None;
        }
        // Live strokes have already written the pixels, bypassing Change::exchange.
        doc.layer_mut(self.layer).content_epoch += 1;
        Some(Change::Pixels(self.layer, self.before))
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

#[test]
fn taper_preserves_crossings_even_after_reentering_the_page() {
    use crate::{brush::Tip, editor::Session};
    for disconnected in [true, false] {
        let mut s = Session::new(Document::new("Taper".into(), 256, 256).unwrap());
        s.brush.tip = Tip::Flick;
        s.brush.diameter = 16;
        s.begin((20., 120.).into()).unwrap();
        s.extend((200., 120.).into()).unwrap();
        if disconnected {
            s.extend((-5., -5.).into()).unwrap();
        }
        s.extend((128., 30.).into()).unwrap();
        s.extend((128., 140.).into()).unwrap();
        s.finish();
        let alpha = |x, y| s.current_layer().pixel(x, y).unwrap_or_default()[3];
        assert_eq!(alpha(134, 120), 255);
        assert_eq!(alpha(134, 139), 0);
        assert_eq!(alpha(134, 80), 255);
        assert!(alpha(128, 138) > 0);
    }
}

#[test]
fn directional_tap_is_a_single_undoable_mark() {
    use crate::{brush::Tip, editor::Session};
    let mut s = Session::new(Document::new("Ink".into(), 256, 256).unwrap());
    s.brush.tip = Tip::Flick;
    let point = (48., 48.).into();
    s.begin(point).unwrap();
    s.input(point, 1., true).unwrap();
    s.finish();
    assert_ne!(s.document.sample(48, 48), [255; 4]);
    assert_eq!(s.past().len(), 1);
    assert_eq!(s.brush.tip, Tip::Flick);
}
