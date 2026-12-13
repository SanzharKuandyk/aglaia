use xilem::kurbo::Point;

mod catalog;
mod ribbon;
mod shelf;
mod stamp;
mod storage;

pub use catalog::Category;
pub(crate) use ribbon::Ribbon;
pub use shelf::{Recipe, Shelf};
pub(crate) use stamp::Neighbors;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tip {
    Round,
    Pencil,
    Nib,
    Wash,
    Rake,
    Flick,
    Lock,
    Silk,
    Shine,
    Pastel,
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
    pub fn cycle_stabilization(&mut self) {
        self.smoothing = match self.smoothing {
            0..35 => 35,
            35..65 => 65,
            65..90 => 90,
            _ => 0,
        };
    }

    pub fn stabilization_label(self) -> String {
        match self.smoothing {
            0 => "Stroke smoothing off · follows your pen directly".into(),
            strength => format!("Stroke smoothing {strength}% · reduces hand wobble"),
        }
    }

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
    pub fn stabilized(self, last: Self, strength: u8, view_scale: f64) -> Self {
        if strength == 0 {
            return self;
        }
        let amount = strength as f64 / 100.;
        // Size the lag in screen pixels, independent of document resolution.
        // Quick sweeps catch up progressively. Slow inking rejects small reversals.
        let distance = self.position.distance(last.position) * view_scale;
        let alpha = 1. - 0.94 * amount / (1. + distance / 14.);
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

#[test]
fn stabilization_attenuates_wobble_in_view_coordinates() {
    let motion = |zoom: f64, level| {
        let mut last = Sample {
            position: Point::ORIGIN,
            pressure: 0.6,
        };
        for i in 1..=30 {
            let y = if i % 2 == 0 { 1.5 } else { -1.5 };
            let raw = Sample {
                position: Point::new(f64::from(i) / zoom, y / zoom),
                pressure: 0.6,
            };
            last = raw.stabilized(last, level, zoom);
        }
        last.position.to_vec2() * zoom
    };
    let steady = motion(1., 90);
    assert!(steady.y.abs() < 0.5);
    assert!(steady.x > 24.);
    assert!((motion(0.125, 90) - motion(4., 90)).hypot() < 1e-7);
    assert_eq!(motion(0.5, 0).y, 1.5);
}
