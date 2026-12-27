//! The same blend choices drive viewport groups, picking and PNG flattening.
//! Formulas follow W3C Compositing and Blending Level 1 plus Porter-Duff Plus
//! for additive glow.

use crate::brush::over;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendGroup {
    Normal,
    Darken,
    Lighten,
    Contrast,
    Color,
}

impl BlendGroup {
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Darken,
        Self::Lighten,
        Self::Contrast,
        Self::Color,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Darken => "Darken",
            Self::Lighten => "Lighten & Glow",
            Self::Contrast => "Contrast",
            Self::Color => "Color",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Blend {
    #[default]
    Normal = 0,
    Multiply = 1,
    Screen = 2,
    Overlay = 3,
    Darken = 4,
    Lighten = 5,
    ColorDodge = 6,
    ColorBurn = 7,
    HardLight = 8,
    SoftLight = 9,
    Add = 10,
    Hue = 11,
    Saturation = 12,
    Color = 13,
    Luminosity = 14,
}

impl Blend {
    pub const ALL: [Self; 15] = [
        Self::Normal,
        Self::Multiply,
        Self::ColorBurn,
        Self::Darken,
        Self::Screen,
        Self::Add,
        Self::ColorDodge,
        Self::Lighten,
        Self::Overlay,
        Self::SoftLight,
        Self::HardLight,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
    ];

    pub fn from_byte(value: u8) -> Option<Self> {
        Some(match value {
            0 => Self::Normal,
            1 => Self::Multiply,
            2 => Self::Screen,
            3 => Self::Overlay,
            4 => Self::Darken,
            5 => Self::Lighten,
            6 => Self::ColorDodge,
            7 => Self::ColorBurn,
            8 => Self::HardLight,
            9 => Self::SoftLight,
            10 => Self::Add,
            11 => Self::Hue,
            12 => Self::Saturation,
            13 => Self::Color,
            14 => Self::Luminosity,
            _ => return None,
        })
    }

    pub fn is_legacy(self) -> bool {
        matches!(self, Self::Normal | Self::Multiply | Self::Screen)
    }

    pub fn group(self) -> BlendGroup {
        match self {
            Self::Normal => BlendGroup::Normal,
            Self::Multiply | Self::ColorBurn | Self::Darken => BlendGroup::Darken,
            Self::Screen | Self::Add | Self::ColorDodge | Self::Lighten => BlendGroup::Lighten,
            Self::Overlay | Self::SoftLight | Self::HardLight => BlendGroup::Contrast,
            Self::Hue | Self::Saturation | Self::Color | Self::Luminosity => BlendGroup::Color,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Screen => "Screen",
            Self::Overlay => "Overlay",
            Self::Darken => "Darken",
            Self::Lighten => "Lighten",
            Self::ColorDodge => "Color Dodge",
            Self::ColorBurn => "Color Burn",
            Self::HardLight => "Hard Light",
            Self::SoftLight => "Soft Light",
            Self::Add => "Add (Glow)",
            Self::Hue => "Hue",
            Self::Saturation => "Saturation",
            Self::Color => "Color",
            Self::Luminosity => "Luminosity",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Normal => "",
            Self::Multiply => "Mul",
            Self::Screen => "Scr",
            Self::Overlay => "Ovl",
            Self::Darken => "Drk",
            Self::Lighten => "Lgt",
            Self::ColorDodge => "Ddg",
            Self::ColorBurn => "Brn",
            Self::HardLight => "Hrd",
            Self::SoftLight => "Sft",
            Self::Add => "Add",
            Self::Hue => "Hue",
            Self::Saturation => "Sat",
            Self::Color => "Col",
            Self::Luminosity => "Lum",
        }
    }

    pub fn next_in_cycle(self) -> Self {
        let index = Self::ALL.iter().position(|&mode| mode == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub fn apply(self, src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
        if src[3] == 0 {
            return dst;
        }
        if self == Self::Add {
            return add_premultiplied(src, dst);
        }
        let mixed = self.mix_source(src, dst);
        over(mixed, dst)
    }

    /// Composite a clipped child onto its base group while keeping the base
    /// group's alpha intact (W3C SrcAtop, or alpha-preserving additive glow).
    pub fn apply_clipped(self, src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
        if src[3] == 0 || dst[3] == 0 {
            return dst;
        }
        let sa = f64::from(src[3]) / 255.;
        if self == Self::Add {
            let mut out = [0; 4];
            for i in 0..3 {
                out[i] = (f64::from(dst[i]) + f64::from(src[i]) * sa)
                    .round()
                    .clamp(0., 255.) as u8;
            }
            out[3] = dst[3];
            return out;
        }
        let s = [0, 1, 2].map(|i| f64::from(src[i]) / 255.);
        let d = [0, 1, 2].map(|i| f64::from(dst[i]) / 255.);
        let blended = self.blend_rgb(s, d);
        let mut out = [0; 4];
        for i in 0..3 {
            let c = blended[i] * sa + d[i] * (1. - sa);
            out[i] = (c.clamp(0., 1.) * 255.).round() as u8;
        }
        out[3] = dst[3];
        out
    }

    fn blend_rgb(self, s: [f64; 3], d: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Normal | Self::Add => s,
            Self::Multiply => [0, 1, 2].map(|i| d[i] * s[i]),
            Self::Screen => [0, 1, 2].map(|i| d[i] + s[i] - d[i] * s[i]),
            Self::Overlay => [0, 1, 2].map(|i| hard_light(s[i], d[i])),
            Self::Darken => [0, 1, 2].map(|i| d[i].min(s[i])),
            Self::Lighten => [0, 1, 2].map(|i| d[i].max(s[i])),
            Self::ColorDodge => [0, 1, 2].map(|i| color_dodge(d[i], s[i])),
            Self::ColorBurn => [0, 1, 2].map(|i| color_burn(d[i], s[i])),
            Self::HardLight => [0, 1, 2].map(|i| hard_light(d[i], s[i])),
            Self::SoftLight => [0, 1, 2].map(|i| soft_light(d[i], s[i])),
            Self::Hue => set_lum(set_sat(s, sat(d)), lum(d)),
            Self::Saturation => set_lum(set_sat(d, sat(s)), lum(d)),
            Self::Color => set_lum(s, lum(d)),
            Self::Luminosity => set_lum(d, lum(s)),
        }
    }

    fn mix_source(self, mut src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
        if self == Self::Normal || dst[3] == 0 {
            return src;
        }
        let s = [0, 1, 2].map(|i| f64::from(src[i]) / 255.);
        let d = [0, 1, 2].map(|i| f64::from(dst[i]) / 255.);
        let blended = self.blend_rgb(s, d);
        let da = f64::from(dst[3]) / 255.;
        for i in 0..3 {
            let c = (1. - da) * s[i] + da * blended[i];
            src[i] = (c.clamp(0., 1.) * 255.).round() as u8;
        }
        src
    }
}

fn add_premultiplied(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    let sa = f64::from(src[3]) / 255.;
    let da = f64::from(dst[3]) / 255.;
    let out_a = (sa + da).min(1.);
    if out_a <= 0. {
        return [0; 4];
    }
    let mut out = [0; 4];
    for i in 0..3 {
        let p = (f64::from(src[i]) / 255. * sa + f64::from(dst[i]) / 255. * da).min(1.);
        out[i] = ((p / out_a).clamp(0., 1.) * 255.).round() as u8;
    }
    out[3] = (out_a * 255.).round() as u8;
    out
}

fn hard_light(cb: f64, cs: f64) -> f64 {
    if cs <= 0.5 {
        cb * (2. * cs)
    } else {
        let s = 2. * cs - 1.;
        cb + s - cb * s
    }
}

fn color_dodge(cb: f64, cs: f64) -> f64 {
    if cb == 0. {
        0.
    } else if cs >= 1. {
        1.
    } else {
        (cb / (1. - cs)).min(1.)
    }
}

fn color_burn(cb: f64, cs: f64) -> f64 {
    if cb >= 1. {
        1.
    } else if cs == 0. {
        0.
    } else {
        1. - ((1. - cb) / cs).min(1.)
    }
}

fn soft_light(cb: f64, cs: f64) -> f64 {
    if cs <= 0.5 {
        cb - (1. - 2. * cs) * cb * (1. - cb)
    } else {
        let d = if cb <= 0.25 {
            ((16. * cb - 12.) * cb + 4.) * cb
        } else {
            cb.sqrt()
        };
        cb + (2. * cs - 1.) * (d - cb)
    }
}

fn lum(c: [f64; 3]) -> f64 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn sat(c: [f64; 3]) -> f64 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn clip_color(mut c: [f64; 3]) -> [f64; 3] {
    let l = lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    if n < 0. && l > n {
        for v in &mut c {
            *v = l + ((*v - l) * l) / (l - n);
        }
    }
    if x > 1. && x > l {
        for v in &mut c {
            *v = l + ((*v - l) * (1. - l)) / (x - l);
        }
    }
    c
}

fn set_lum(mut c: [f64; 3], l: f64) -> [f64; 3] {
    let d = l - lum(c);
    for v in &mut c {
        *v += d;
    }
    clip_color(c)
}

fn set_sat(c: [f64; 3], s: f64) -> [f64; 3] {
    let mut order = [0usize, 1, 2];
    order.sort_by(|&a, &b| c[a].total_cmp(&c[b]));
    let [min, mid, max] = order;
    let mut out = [0.; 3];
    if c[max] > c[min] {
        out[mid] = ((c[mid] - c[min]) * s) / (c[max] - c[min]);
        out[max] = s;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_modes_round_trip_bytes_and_preserve_identities() {
        for mode in Blend::ALL {
            assert_eq!(Blend::from_byte(mode as u8), Some(mode));
            assert!(!mode.label().is_empty());
        }
        assert_eq!(Blend::from_byte(255), None);
        assert_eq!(
            Blend::Multiply.apply([255, 255, 255, 255], [120, 80, 40, 255]),
            [120, 80, 40, 255]
        );
        assert_eq!(
            Blend::Screen.apply([0, 0, 0, 255], [120, 80, 40, 255]),
            [120, 80, 40, 255]
        );
        assert_eq!(
            Blend::Add.apply([100, 50, 200, 255], [100, 220, 100, 255]),
            [200, 255, 255, 255]
        );
        // Clipping must never leak outside transparent base pixels.
        for mode in Blend::ALL {
            assert_eq!(
                mode.apply_clipped([200, 150, 100, 255], [0, 0, 0, 0]),
                [0; 4]
            );
        }
        let clipped = Blend::Multiply.apply_clipped([128, 128, 128, 255], [200, 100, 50, 128]);
        assert_eq!(clipped[3], 128);
        assert!(clipped[0] < 200);
        // True SrcAtop must not mix (1 - da) * src into semi-transparent base edges.
        assert_eq!(
            Blend::Multiply.apply_clipped([255, 255, 255, 255], [0, 0, 0, 64]),
            [0, 0, 0, 64]
        );
        // Clipped Add must keep base alpha intact (black glow adds zero light).
        assert_eq!(
            Blend::Add.apply_clipped([0, 0, 0, 255], [200, 100, 50, 128]),
            [200, 100, 50, 128]
        );
    }
}
