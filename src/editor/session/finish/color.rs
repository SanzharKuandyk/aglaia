//! Per-pixel color grading math for the Finish panel:
//! Hue/Saturation/Lightness shifts, monotonic cubic Tone Curves with cool/warm
//! split toning, and OKLab-interpolated Gradient Maps.

use super::super::oklab::lerp_oklab_u8;

const CURVE_INTERVAL: f64 = 0.25;
const SHADOW_GAIN: f64 = 0.0042;
const MIDTONE_GAIN: f64 = 0.0045;
const HIGHLIGHT_GAIN: f64 = 0.0042;
const SPLIT_MAX_SLIDER: f64 = 50.;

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
    /// Evaluate the 5-point monotonic luminance transfer curve at `x` in `0..=1`.
    pub fn evaluate(self, x: f64) -> f64 {
        let ys = [
            0.,
            (0.25 + f64::from(self.shadows) * SHADOW_GAIN).clamp(0.02, 0.92),
            (0.50 + f64::from(self.midtones) * MIDTONE_GAIN).clamp(0.04, 0.96),
            (0.75 + f64::from(self.highlights) * HIGHLIGHT_GAIN).clamp(0.08, 0.98),
            1.,
        ];
        eval_monotonic_5(ys, x.clamp(0., 1.))
    }

    pub(super) fn luts(self) -> ([u8; 256], [u8; 256], [u8; 256]) {
        let mut r = [0u8; 256];
        let mut g = [0u8; 256];
        let mut b = [0u8; 256];
        let split = f64::from(self.split_tone) / SPLIT_MAX_SLIDER;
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

/// Build a 256-entry luminance lookup table interpolated through OKLab.
pub(super) fn gradient_lut(stops: [[u8; 3]; 4]) -> [[u8; 3]; 256] {
    let mut lut = [[0u8; 3]; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let pos = i as f64 / 255. * 3.;
        let seg = (pos.floor() as usize).min(2);
        let t = (pos - seg as f64).clamp(0., 1.);
        *slot = lerp_oklab_u8(stops[seg], stops[seg + 1], t);
    }
    lut
}

pub(super) fn apply_hsv(pixel: [u8; 4], hsv: HsvParams) -> [u8; 4] {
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

/// Fritsch-Carlson monotonic cubic interpolation across five equally spaced knots.
fn eval_monotonic_5(y: [f64; 5], x: f64) -> f64 {
    let d = [
        (y[1] - y[0]) / CURVE_INTERVAL,
        (y[2] - y[1]) / CURVE_INTERVAL,
        (y[3] - y[2]) / CURVE_INTERVAL,
        (y[4] - y[3]) / CURVE_INTERVAL,
    ];
    let mut m = [d[0], 0., 0., 0., d[3]];
    for i in 1..4 {
        if d[i - 1] * d[i] > 0. {
            m[i] = 2. * d[i - 1] * d[i] / (d[i - 1] + d[i]);
        }
    }
    let idx = ((x / CURVE_INTERVAL).floor() as usize).min(3);
    let t = ((x - idx as f64 * CURVE_INTERVAL) / CURVE_INTERVAL).clamp(0., 1.);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2. * t3 - 3. * t2 + 1.;
    let h10 = t3 - 2. * t2 + t;
    let h01 = -2. * t3 + 3. * t2;
    let h11 = t3 - t2;
    (h00 * y[idx]
        + h10 * CURVE_INTERVAL * m[idx]
        + h01 * y[idx + 1]
        + h11 * CURVE_INTERVAL * m[idx + 1])
        .clamp(0., 1.)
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
