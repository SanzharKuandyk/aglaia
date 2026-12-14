//! Perceptual OKLab color-space conversion and premultiplied mixing.
//! Mixing in OKLab preserves lightness and chroma across warm-to-cool
//! transitions instead of producing muddy gray midpoints.

const SRGB_LINEAR_THRESHOLD: f64 = 0.04045;
const LINEAR_SRGB_THRESHOLD: f64 = 0.003_130_8;
const ALPHA_EPSILON: f64 = 1e-4;

fn srgb_to_linear(channel: f64) -> f64 {
    if channel <= SRGB_LINEAR_THRESHOLD {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(channel: f64) -> f64 {
    let channel = channel.clamp(0., 1.);
    if channel <= LINEAR_SRGB_THRESHOLD {
        12.92 * channel
    } else {
        1.055 * channel.powf(1. / 2.4) - 0.055
    }
}

pub(crate) fn srgb_to_oklab(rgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = rgb.map(srgb_to_linear);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

pub(crate) fn oklab_to_srgb([l, a, b]: [f64; 3]) -> [f64; 3] {
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        linear_to_srgb(4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_),
        linear_to_srgb(-1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_),
        linear_to_srgb(-0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701_0 * s_),
    ]
}

/// Interpolate two 8-bit sRGB colors perceptually through OKLab.
pub(crate) fn lerp_oklab_u8(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let t = t.clamp(0., 1.);
    let la = srgb_to_oklab(a.map(|c| f64::from(c) / 255.));
    let lb = srgb_to_oklab(b.map(|c| f64::from(c) / 255.));
    let mixed = oklab_to_srgb([
        la[0] * (1. - t) + lb[0] * t,
        la[1] * (1. - t) + lb[1] * t,
        la[2] * (1. - t) + lb[2] * t,
    ]);
    mixed.map(|c| (c * 255.).round().clamp(0., 255.) as u8)
}

/// Blend two premultiplied RGBA colors in OKLab while interpolating alpha linearly.
pub(crate) fn mix_oklab_premul(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let t = t.clamp(0., 1.);
    let out_a = (a[3] * (1. - t) + b[3] * t).clamp(0., 1.);
    if out_a <= ALPHA_EPSILON {
        return [0.; 4];
    }
    if a[3] <= ALPHA_EPSILON {
        return [
            b[0] / b[3] * out_a,
            b[1] / b[3] * out_a,
            b[2] / b[3] * out_a,
            out_a,
        ];
    }
    if b[3] <= ALPHA_EPSILON {
        return [
            a[0] / a[3] * out_a,
            a[1] / a[3] * out_a,
            a[2] / a[3] * out_a,
            out_a,
        ];
    }
    let ca = srgb_to_oklab([a[0] / a[3], a[1] / a[3], a[2] / a[3]]);
    let cb = srgb_to_oklab([b[0] / b[3], b[1] / b[3], b[2] / b[3]]);
    let weight = (b[3] * t) / out_a;
    let mixed = oklab_to_srgb([
        ca[0] * (1. - weight) + cb[0] * weight,
        ca[1] * (1. - weight) + cb[1] * weight,
        ca[2] * (1. - weight) + cb[2] * weight,
    ]);
    [mixed[0] * out_a, mixed[1] * out_a, mixed[2] * out_a, out_a]
}
