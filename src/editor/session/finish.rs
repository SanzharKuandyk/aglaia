//! Live-preview finishing adjustments on the active raster layer:
//! Hue/Saturation/Lightness, Tone Curve (with cool/warm split), Gaussian Blur
//! and Gradient Map. Preview writes directly to the layer from an Arc-shared
//! tile snapshot; Apply commits one undoable patch and Cancel restores cleanly.

use std::collections::BTreeMap;

use xilem::kurbo::Rect;

use crate::{
    document::{LayerId, MAX_TILES, Tile, TileKey},
    editor::Selection,
};

use super::{
    Session,
    history::{Change, Patch},
};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HsvParams {
    pub hue: i16,
    pub saturation: i8,
    pub lightness: i8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CurveParams {
    pub shadows: i8,
    pub midtones: i8,
    pub highlights: i8,
    pub split_tone: i8,
}

impl CurveParams {
    pub fn evaluate(self, x: f64) -> f64 {
        let ys = [
            0.,
            (0.25 + f64::from(self.shadows) * 0.0042).clamp(0.02, 0.92),
            (0.50 + f64::from(self.midtones) * 0.0045).clamp(0.04, 0.96),
            (0.75 + f64::from(self.highlights) * 0.0042).clamp(0.08, 0.98),
            1.,
        ];
        eval_monotonic_5(ys, x.clamp(0., 1.))
    }

    fn luts(self) -> ([u8; 256], [u8; 256], [u8; 256]) {
        let mut r = [0u8; 256];
        let mut g = [0u8; 256];
        let mut b = [0u8; 256];
        let split = f64::from(self.split_tone) / 50.;
        for i in 0..256 {
            let x = i as f64 / 255.;
            let base = self.evaluate(x);
            // Positive split cools highlights (blue up) and warms shadows (red/gold up).
            let shadow_w = (1. - x) * x * 4. * (1. - x);
            let light_w = (1. - x) * x * 4. * x;
            let rc = (base + split * (0.09 * shadow_w - 0.06 * light_w)).clamp(0., 1.);
            let gc = (base + split * (0.02 * shadow_w + 0.01 * light_w)).clamp(0., 1.);
            let bc = (base + split * (-0.08 * shadow_w + 0.10 * light_w)).clamp(0., 1.);
            r[i] = (rc * 255.).round() as u8;
            g[i] = (gc * 255.).round() as u8;
            b[i] = (bc * 255.).round() as u8;
        }
        (r, g, b)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GradientPreset {
    #[default]
    Skin,
    Sunset,
    Moonlight,
    Sakura,
    Sepia,
    FromInk,
}

impl GradientPreset {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Skin, "Skin"),
        (Self::Sunset, "Sunset"),
        (Self::Moonlight, "Moon"),
        (Self::Sakura, "Sakura"),
        (Self::Sepia, "Sepia"),
        (Self::FromInk, "Ink"),
    ];

    pub fn stops(self, ink: [u8; 4]) -> [[u8; 3]; 4] {
        match self {
            Self::Skin => [
                [52, 34, 62],
                [172, 102, 108],
                [244, 196, 168],
                [255, 245, 232],
            ],
            Self::Sunset => [
                [26, 22, 68],
                [152, 54, 118],
                [242, 138, 92],
                [255, 236, 178],
            ],
            Self::Moonlight => [
                [14, 22, 46],
                [48, 86, 134],
                [142, 188, 218],
                [238, 246, 255],
            ],
            Self::Sakura => [
                [64, 28, 52],
                [188, 92, 132],
                [248, 186, 206],
                [255, 244, 248],
            ],
            Self::Sepia => [
                [36, 24, 18],
                [122, 82, 54],
                [206, 166, 122],
                [252, 240, 216],
            ],
            Self::FromInk => {
                let (h, s, l) = rgb_to_hsl(ink[0], ink[1], ink[2]);
                let dark = hsl_to_rgb(
                    (h - 24.).rem_euclid(360.),
                    (s + 0.14).clamp(0.15, 0.9),
                    0.14,
                );
                let mid = hsl_to_rgb(h, s.max(0.22), l.clamp(0.32, 0.62));
                let warm = hsl_to_rgb((h + 18.).rem_euclid(360.), (s * 0.72).clamp(0.1, 0.8), 0.78);
                let light = hsl_to_rgb(
                    (h + 26.).rem_euclid(360.),
                    (s * 0.28).clamp(0.04, 0.35),
                    0.95,
                );
                [dark, mid, warm, light]
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GradientParams {
    pub preset: GradientPreset,
    pub strength: u8,
}

impl Default for GradientParams {
    fn default() -> Self {
        Self {
            preset: GradientPreset::Skin,
            strength: 100,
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
        if !layer.visible {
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
        });
        Ok(())
    }

    pub fn update_finish(&mut self, edit: impl FnOnce(&mut FinishDraft)) {
        let Some(mut draft) = self.finish.take() else {
            return;
        };
        draft.ink = self.brush.ink;
        edit(&mut draft);
        self.render_finish(&draft);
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

    fn render_finish(&mut self, draft: &FinishDraft) {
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
                FinishMode::Blur => blur_tiles(
                    &draft.original,
                    draft.selection.as_ref(),
                    paint_bounds,
                    draft.blur_radius,
                    available,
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
                    Tile::Pixels(std::sync::Arc::new(bytes))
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

fn blur_tiles(
    original: &BTreeMap<TileKey, Tile>,
    selection: Option<&Selection>,
    paint_bounds: Rect,
    radius: u8,
    available_tiles: usize,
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
    if w == 0 || h == 0 || w * h > 8_388_608 {
        return original.clone();
    }
    let (x0, y0) = (region.x0 as i32, region.y0 as i32);
    let mut buf = vec![[0f32; 4]; w * h];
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
                    buf[row + (overlap.x0 as i32 - x0) as usize + i] = [
                        f32::from(p[0]) * a,
                        f32::from(p[1]) * a,
                        f32::from(p[2]) * a,
                        a * 255.,
                    ];
                }
            }
        }
    }
    // 3 separable sliding-window box passes approximate a smooth Gaussian in O(W*H).
    let pass_r = (r * 2 / 3).max(1);
    let mut scratch = vec![[0f32; 4]; w * h];
    for _ in 0..3 {
        box_blur_h(&buf, &mut scratch, w, h, pass_r);
        box_blur_v(&scratch, &mut buf, w, h, pass_r);
    }

    let mut out = if selection.is_some() {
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
                    let c = buf[row + i];
                    let a = c[3].round().clamp(0., 255.) as u8;
                    if a == 0 {
                        *dst = [0; 4];
                    } else {
                        let inv = 255. / c[3].max(1e-3);
                        *dst = [
                            (c[0] * inv).round().clamp(0., 255.) as u8,
                            (c[1] * inv).round().clamp(0., 255.) as u8,
                            (c[2] * inv).round().clamp(0., 255.) as u8,
                            a,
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

fn box_blur_h(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, r: usize) {
    let inv = 1. / (2 * r + 1) as f32;
    for y in 0..h {
        let row = y * w;
        let mut sum = [0f32; 4];
        for i in 0..=r {
            let p = src[row + i.min(w - 1)];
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
    for x in 0..w {
        let mut sum = [0f32; 4];
        for i in 0..=r {
            let p = src[i.min(h - 1) * w + x];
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

fn eval_monotonic_5(y: [f64; 5], x: f64) -> f64 {
    const H: f64 = 0.25;
    let d = [
        (y[1] - y[0]) / H,
        (y[2] - y[1]) / H,
        (y[3] - y[2]) / H,
        (y[4] - y[3]) / H,
    ];
    let mut m = [d[0], 0., 0., 0., d[3]];
    for i in 1..4 {
        if d[i - 1] * d[i] > 0. {
            m[i] = 2. * d[i - 1] * d[i] / (d[i - 1] + d[i]);
        }
    }
    let idx = ((x / H).floor() as usize).min(3);
    let t = ((x - idx as f64 * H) / H).clamp(0., 1.);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2. * t3 - 3. * t2 + 1.;
    let h10 = t3 - 2. * t2 + t;
    let h01 = -2. * t3 + 3. * t2;
    let h11 = t3 - t2;
    (h00 * y[idx] + h10 * H * m[idx] + h01 * y[idx + 1] + h11 * H * m[idx + 1]).clamp(0., 1.)
}

fn gradient_lut(stops: [[u8; 3]; 4]) -> [[u8; 3]; 256] {
    let mut lut = [[0u8; 3]; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let pos = i as f64 / 255. * 3.;
        let seg = (pos.floor() as usize).min(2);
        let t = (pos - seg as f64).clamp(0., 1.);
        let a = stops[seg];
        let b = stops[seg + 1];
        *slot = [
            (f64::from(a[0]) * (1. - t) + f64::from(b[0]) * t).round() as u8,
            (f64::from(a[1]) * (1. - t) + f64::from(b[1]) * t).round() as u8,
            (f64::from(a[2]) * (1. - t) + f64::from(b[2]) * t).round() as u8,
        ];
    }
    lut
}

fn apply_hsv(pixel: [u8; 4], hsv: HsvParams) -> [u8; 4] {
    let (h, s, l) = rgb_to_hsl(pixel[0], pixel[1], pixel[2]);
    let nh = (h + f64::from(hsv.hue)).rem_euclid(360.);
    let sat = f64::from(hsv.saturation) / 100.;
    let ns = if sat >= 0. {
        s + (1. - s) * sat
    } else {
        s * (1. + sat)
    }
    .clamp(0., 1.);
    let light = f64::from(hsv.lightness) / 100.;
    let nl = if light >= 0. {
        l + (1. - l) * light
    } else {
        l * (1. + light)
    }
    .clamp(0., 1.);
    let [r, g, b] = hsl_to_rgb(nh, ns, nl);
    [r, g, b, pixel[3]]
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (r, g, b) = (
        f64::from(r) / 255.,
        f64::from(g) / 255.,
        f64::from(b) / 255.,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d <= 1e-6 {
        return (0., 0., l);
    }
    let s = if l > 0.5 {
        d / (2. - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() <= 1e-6 {
        ((g - b) / d + if g < b { 6. } else { 0. }) * 60.
    } else if (max - g).abs() <= 1e-6 {
        ((b - r) / d + 2.) * 60.
    } else {
        ((r - g) / d + 4.) * 60.
    };
    (h.rem_euclid(360.), s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [u8; 3] {
    if s <= 1e-6 {
        let v = (l * 255.).round().clamp(0., 255.) as u8;
        return [v, v, v];
    }
    let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
    let p = 2. * l - q;
    let hk = h / 360.;
    let channel = |t: f64| {
        let t = t.rem_euclid(1.);
        let v = if t < 1. / 6. {
            p + (q - p) * 6. * t
        } else if t < 0.5 {
            q
        } else if t < 2. / 3. {
            p + (q - p) * (2. / 3. - t) * 6.
        } else {
            p
        };
        (v * 255.).round().clamp(0., 255.) as u8
    };
    [channel(hk + 1. / 3.), channel(hk), channel(hk - 1. / 3.)]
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
        // Blur spreads alpha outside the original 20..30 square cleanly.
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
