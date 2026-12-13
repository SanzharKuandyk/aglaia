mod catalog;
mod stamp;
mod storage;
pub use catalog::Category;
mod shelf;
pub use shelf::{Recipe, Shelf};
use xilem::kurbo::Point;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tip {
    Round,
    Pencil,
    Nib,
    Wash,
    Rake,
    Flat,
    Air,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Fast,
    Balanced,
    Fine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brush {
    pub diameter: u32,
    pub ink: [u8; 4],
    pub tip: Tip,
    pub opacity: u8,
    pub hardness: u8,
    pub sensitivity: u8,
    pub grain: u8,
    pub quality: Quality,
    pub smoothing: u8,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            diameter: 16,
            ink: [24, 40, 60, 255],
            tip: Tip::Round,
            opacity: 100,
            hardness: 100,
            sensitivity: 70,
            grain: 0,
            quality: Quality::Balanced,
            smoothing: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Sample {
    pub position: Point,
    pub pressure: f64,
}

impl Brush {
    pub fn preset(self, tip: Tip) -> Self {
        let base = catalog::starters()
            .into_iter()
            .find(|r| r.brush.tip == tip)
            .expect("every tip has a preset")
            .brush;
        Self {
            ink: self.ink,
            ..base
        }
    }
}

/// Smooth pen jitter with bounded lag. Long moves and pen-up reach the real tip.
impl Sample {
    pub fn stabilized(self, last: Self, strength: u8) -> Self {
        if strength == 0 {
            return self;
        }
        let amount = strength as f64 / 100.;
        let distance = self.position.distance(last.position);
        let alpha = (1. - 0.92 * amount + distance / 48.).clamp(0.13, 1.);
        Self {
            position: last.position.lerp(self.position, alpha),
            pressure: last.pressure + (self.pressure - last.pressure) * alpha.max(0.55),
        }
    }
}

/// Source over destination, keeping straight RGBA8 in storage.
pub fn over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    if src[3] == 255 || dst[3] == 0 {
        return src;
    }
    let a = src[3] as u32 * 255;
    let b = dst[3] as u32 * (255 - src[3] as u32);
    let mut out = [0; 4];
    for i in 0..3 {
        out[i] = ((src[i] as u32 * a + dst[i] as u32 * b + (a + b) / 2) / (a + b)) as u8
    }
    out[3] = ((a + b + 127) / 255) as u8;
    out
}
