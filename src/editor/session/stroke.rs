use std::collections::BTreeMap;

use xilem::kurbo::{Point, Vec2};

use crate::{
    brush::{Brush, Neighbors, Ribbon, Sample, SpanStep, Tip, jitter_ink, over},
    document::{Document, EDGE, Layer, LayerId, MAX_TILES, TILE_BYTES, TileKey},
    editor::{MAX_SEGMENT_PX, Selection},
};

use super::{
    history::{Change, Patch},
    oklab::mix_oklab_premul,
};

const PICKUP_SAMPLE_SPREAD: f64 = 0.42;
const SMUDGE_STRENGTH_SCALE: f64 = 0.58;
const BLENDER_PULL_RATE: f64 = 0.28;
const WET_DILUTION_BOOST: f64 = 0.42;
const WET_PULL_RATE: f64 = 0.44;
const WET_RECHARGE_RATE: f64 = 0.34;
const MAX_POOLED_COVERAGE_TILES: usize = 32;

/// Reusable pool of per-tile coverage masks so interactive strokes avoid
/// repeatedly allocating and freeing 16 KB buffers on every pen-down.
#[derive(Default)]
pub(super) struct CoveragePool(Vec<Vec<u8>>);

impl CoveragePool {
    fn take(&mut self) -> Vec<u8> {
        if let Some(mut buf) = self.0.pop() {
            buf.fill(0);
            buf
        } else {
            vec![0; TILE_BYTES / 4]
        }
    }

    fn recycle(&mut self, map: BTreeMap<TileKey, Vec<u8>>) {
        for (_, buf) in map {
            if self.0.len() >= MAX_POOLED_COVERAGE_TILES {
                break;
            }
            self.0.push(buf);
        }
    }
}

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

/// Sample premultiplied RGBA under the brush footprint using a 5-point cross.
fn sample_pickup(layer: &Layer, center: Point, radius: f64) -> [f64; 4] {
    let spread = (radius * PICKUP_SAMPLE_SPREAD).max(0.5);
    let points = [
        center,
        center + Vec2::new(spread, 0.),
        center + Vec2::new(-spread, 0.),
        center + Vec2::new(0., spread),
        center + Vec2::new(0., -spread),
    ];
    let mut sum = [0.; 4];
    for p in points {
        if let Some([r, g, b, a]) = layer.pixel(p.x.floor() as i32, p.y.floor() as i32) {
            let af = f64::from(a) / 255.;
            sum[0] += f64::from(r) / 255. * af;
            sum[1] += f64::from(g) / 255. * af;
            sum[2] += f64::from(b) / 255. * af;
            sum[3] += af;
        }
    }
    sum.map(|v| v / points.len() as f64)
}

fn smudge_pixel(pickup: [f64; 4], dst: [u8; 4], strength: f64, alpha_locked: bool) -> [u8; 4] {
    let t = (strength * SMUDGE_STRENGTH_SCALE).clamp(0., 1.);
    if t <= 0. {
        return dst;
    }
    let da = f64::from(dst[3]) / 255.;
    if alpha_locked {
        if dst[3] == 0 || pickup[3] <= 1e-4 {
            return dst;
        }
        let pr = pickup[0] / pickup[3];
        let pg = pickup[1] / pickup[3];
        let pb = pickup[2] / pickup[3];
        let blend = t * pickup[3];
        return [
            ((f64::from(dst[0]) / 255. * (1. - blend) + pr * blend) * 255.)
                .round()
                .clamp(0., 255.) as u8,
            ((f64::from(dst[1]) / 255. * (1. - blend) + pg * blend) * 255.)
                .round()
                .clamp(0., 255.) as u8,
            ((f64::from(dst[2]) / 255. * (1. - blend) + pb * blend) * 255.)
                .round()
                .clamp(0., 255.) as u8,
            dst[3],
        ];
    }
    let dp = [
        f64::from(dst[0]) / 255. * da,
        f64::from(dst[1]) / 255. * da,
        f64::from(dst[2]) / 255. * da,
        da,
    ];
    let out_a = (dp[3] * (1. - t) + pickup[3] * t).clamp(0., 1.);
    if out_a <= 1. / 510. {
        return [0; 4];
    }
    [
        (((dp[0] * (1. - t) + pickup[0] * t) / out_a) * 255.)
            .round()
            .clamp(0., 255.) as u8,
        (((dp[1] * (1. - t) + pickup[1] * t) / out_a) * 255.)
            .round()
            .clamp(0., 255.) as u8,
        (((dp[2] * (1. - t) + pickup[2] * t) / out_a) * 255.)
            .round()
            .clamp(0., 255.) as u8,
        (out_a * 255.).round().clamp(0., 255.) as u8,
    ]
}

pub(super) struct Stroke {
    layer: LayerId,
    brush: Brush,
    last: Option<Sample>,
    heading: Option<Vec2>,
    dab_counter: u32,
    pickup: Option<[f64; 4]>,
    ribbon: Ribbon,
    before: Patch,
    coverage: BTreeMap<TileKey, Vec<u8>>,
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
            last: None,
            heading: None,
            dab_counter: 0,
            pickup: None,
            ribbon: Default::default(),
            before: Patch::new(),
            coverage: BTreeMap::new(),
            pool,
            tile_count,
            clip,
        }
    }

    pub fn disconnect(&mut self) {
        self.ribbon.disconnect();
        self.last = None;
        self.heading = None;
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
        let erasing = self.brush.ink[3] == 0;
        if alpha_locked && erasing {
            return Ok(());
        }
        let brush = self.brush;
        let is_wet = !erasing && brush.is_wet();
        let is_blender = !erasing && brush.tip == Tip::Blender;
        let is_flow = !erasing && !is_wet && brush.flow < 100;
        let max_alpha = ((u32::from(brush.opacity) * 255 + 50) / 100) as u8;
        let mut dab_max_alpha = brush.pressure_alpha_ceiling(to.pressure);
        let mut active_ink = brush.ink;
        let mut active_pickup = self.pickup;
        let mut full = false;
        let jitter = brush.jitter;
        let wet_amount = f64::from(brush.wet) / 100.;
        let clip_ref = &self.clip;
        let before = &mut self.before;
        let coverage = &mut self.coverage;
        let pool = &mut self.pool;
        let tile_count = &mut self.tile_count;

        let mut apply_row = |layer: &mut Layer,
                             y: i32,
                             mut x: i32,
                             mut values: &[u8],
                             row_ink: [u8; 4],
                             row_pickup: Option<[f64; 4]>,
                             ceiling: u8| {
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
            while !values.is_empty() && !full {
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
                            full = true;
                            break;
                        }
                        *tile_count += 1;
                    }
                    before.entry(key).or_insert_with(|| old.cloned());
                    let tile = layer.raster_mut().entry(key).or_default();
                    let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
                    let flow_scale = f64::from(brush.flow) / 100.;
                    for (i, &a) in span.iter().enumerate() {
                        if a == 0 {
                            continue;
                        }
                        if is_blender {
                            let pickup = row_pickup.unwrap_or([0.; 4]);
                            let strength = (f64::from(a) / 255.) * flow_scale;
                            pixels[i] = smudge_pixel(pickup, pixels[i], strength, alpha_locked);
                        } else {
                            let eff = ((f64::from(a) * flow_scale).round() as u8).max(1);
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
                        full = true;
                        break;
                    }
                    *tile_count += 1;
                }
                let original = before.entry(key).or_insert_with(|| old.cloned());
                let tile = layer.raster_mut().entry(key).or_default();
                let pixels = tile.edit()[start..start + n * 4].as_chunks_mut::<4>().0;
                for (i, (m, &a)) in mask.iter_mut().zip(span).enumerate() {
                    if a == 0 {
                        continue;
                    }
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
                    let offset = start + i * 4;
                    let dst = original.as_ref().map_or([0; 4], |t| t.pixel(offset));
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
        };

        if brush.tip.directional() && !erasing {
            self.ribbon.extend(brush, to, bounds, &mut |y, x, values| {
                apply_row(layer, y, x, values, active_ink, active_pickup, max_alpha);
            })?;
        } else {
            if self.last.is_some_and(|last| {
                last.position == to.position && last.pressure == to.pressure && last.tilt == to.tilt
            }) {
                return Ok(());
            }
            let mut heading = self.heading;
            let mut counter = self.dab_counter;
            brush.spans(
                self.last,
                to,
                neighbors,
                bounds,
                &mut heading,
                &mut counter,
                |step| match step {
                    SpanStep::Dab(dab) => {
                        dab_max_alpha = brush.pressure_alpha_ceiling(dab.pressure);
                        let base_ink = if jitter > 0 && !erasing {
                            jitter_ink(brush.ink, jitter, dab.seed)
                        } else {
                            brush.ink
                        };
                        if is_wet {
                            let sampled = sample_pickup(layer, dab.center, dab.radius);
                            let ink_p = [
                                f64::from(base_ink[0]) / 255.,
                                f64::from(base_ink[1]) / 255.,
                                f64::from(base_ink[2]) / 255.,
                                1.,
                            ];
                            // Light pressure dilutes wet brushes into soft canvas blending;
                            // firmer pressure loads fresh pigment for single-brush blending.
                            let press = dab.pressure.clamp(0.05, 1.);
                            let diluted_wet = (wet_amount
                                + (1. - press) * WET_DILUTION_BOOST * wet_amount)
                                .clamp(0., 0.98);
                            let next_pickup = match active_pickup {
                                None => {
                                    if is_blender {
                                        sampled
                                    } else {
                                        let mix = diluted_wet * sampled[3];
                                        mix_oklab_premul(ink_p, sampled, mix)
                                    }
                                }
                                Some(prev) => {
                                    if is_blender {
                                        mix_oklab_premul(prev, sampled, BLENDER_PULL_RATE)
                                    } else {
                                        let pull = diluted_wet * WET_PULL_RATE * sampled[3];
                                        let pulled = mix_oklab_premul(prev, sampled, pull);
                                        let charge = (1. - diluted_wet)
                                            * WET_RECHARGE_RATE
                                            * (0.25 + 0.75 * press);
                                        mix_oklab_premul(pulled, ink_p, charge)
                                    }
                                }
                            };
                            active_pickup = Some(next_pickup);
                            if !is_blender {
                                let a = next_pickup[3].max(1e-4);
                                active_ink = [
                                    ((next_pickup[0] / a) * 255.).round().clamp(0., 255.) as u8,
                                    ((next_pickup[1] / a) * 255.).round().clamp(0., 255.) as u8,
                                    ((next_pickup[2] / a) * 255.).round().clamp(0., 255.) as u8,
                                    255,
                                ];
                            }
                        } else {
                            active_ink = base_ink;
                        }
                    }
                    SpanStep::Row { y, x, alpha } => {
                        apply_row(layer, y, x, alpha, active_ink, active_pickup, dab_max_alpha)
                    }
                },
            );
            self.heading = heading;
            self.dab_counter = counter;
            self.pickup = active_pickup;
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
        let mut pool = self.pool;
        pool.recycle(self.coverage);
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
        *recycle_to = pool;
        Change::Pixels(self.layer, self.before).exchange(doc, active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

        let point = Sample::at((127.5, 64.5).into(), 1.);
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
    fn flow_accumulates_pigment_toward_opacity_ceiling_in_one_stroke() {
        let mut doc = Document::new("Flow".into(), 128, 128).unwrap();
        let id = doc.layers[0].id;
        let brush = Brush {
            tip: Tip::Round,
            diameter: 24,
            opacity: 80,
            flow: 20,
            ink: [10, 20, 30, 255],
            ..Brush::default()
        };
        let mut stroke = Stroke::new(id, brush, doc.tile_count(), None);
        stroke
            .paint(&mut doc, Sample::at((64., 64.).into(), 1.))
            .unwrap();
        let first = doc.layers[0].pixel(64, 64).unwrap()[3];
        for i in 1..=10 {
            let x = if i % 2 == 0 { 64. } else { 66. };
            stroke
                .paint(&mut doc, Sample::at((x, 64.).into(), 1.))
                .unwrap();
        }
        let built = doc.layers[0].pixel(64, 64).unwrap()[3];
        let ceiling = ((80u32 * 255 + 50) / 100) as u8;
        assert!(first > 0 && built > first && built <= ceiling);
        assert!(stroke.finish(&mut doc).is_some());
    }

    #[test]
    fn light_touch_pencil_stays_delicate_and_scales_smoothly_with_pressure() {
        let pencil = crate::brush::Shelf::default().active().brush;
        let peak_alpha = |pressure: f64| {
            let mut doc = Document::new("Pressure".into(), 128, 128).unwrap();
            let id = doc.layers[0].id;
            let mut stroke = Stroke::new(id, pencil, doc.tile_count(), None);
            for step in 0..=16 {
                let x = 24. + f64::from(step) * 4.;
                stroke
                    .paint(&mut doc, Sample::at((x, 64.).into(), pressure))
                    .unwrap();
            }
            stroke.finish(&mut doc);
            (24..=88)
                .filter_map(|x| doc.layers[0].pixel(x, 64).map(|p| p[3]))
                .max()
                .unwrap_or(0)
        };
        let light = peak_alpha(0.08);
        let medium = peak_alpha(0.50);
        let firm = peak_alpha(1.00);
        assert!(
            light > 0 && light <= 65,
            "feather-light 8% touch should stay delicate, got alpha {light}"
        );
        assert!(
            medium > light + 25 && firm > medium + 25,
            "pressure should ramp smoothly: light={light}, medium={medium}, firm={firm}"
        );
    }

    #[test]
    fn wet_blender_pulls_existing_color_across_without_adding_ink() {
        use crate::document::Tile;

        let mut doc = Document::new("Wet".into(), 128, 128).unwrap();
        let id = doc.layers[0].id;
        let mut tile = Tile::default();
        for y in 40..80 {
            for x in 20..60 {
                let offset = (y * EDGE as usize + x) * 4;
                tile.edit()[offset..offset + 4].copy_from_slice(&[240, 60, 40, 255]);
            }
        }
        doc.layers[0]
            .raster_mut()
            .insert(TileKey { x: 0, y: 0 }, tile);

        let blender = Brush {
            tip: Tip::Blender,
            diameter: 28,
            opacity: 100,
            flow: 85,
            wet: 100,
            hardness: 30,
            ink: [0, 0, 255, 255], // Must NOT deposit blue ink!
            ..Brush::default()
        };
        let mut stroke = Stroke::new(id, blender, doc.tile_count(), None);
        for x in (45..=76).step_by(3) {
            stroke
                .paint(&mut doc, Sample::at((f64::from(x), 60.).into(), 1.))
                .unwrap();
        }
        assert!(stroke.finish(&mut doc).is_some());
        let pulled = doc.layers[0].pixel(64, 60).unwrap_or_default();
        assert!(pulled[3] > 0, "blender should pull red paint past x=60");
        assert!(
            pulled[0] > 180 && pulled[2] < 80,
            "must keep warm red, not blue ink: {pulled:?}"
        );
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
}
