use std::f64::consts::TAU;

use xilem::kurbo::Point;

mod catalog;
mod ribbon;
mod shelf;
mod stamp;
mod storage;

pub use catalog::Category;
pub(crate) use ribbon::Ribbon;
pub use shelf::{Recipe, Shelf};
pub(crate) use stamp::{
    BRISTLES, FLAT_MAJOR_RATIO, FLAT_MINOR_RATIO, Neighbors, PreviousStamp, SpanStep,
    WEDGE_ALONG_RATIO, WEDGE_HARD_OFFSET, jitter_ink, tilt_shading_amount, tilt_shading_axes,
};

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
    Bristle,
    Blender,
    Wedge,
    OutlineLock,
    ShadeRibbon,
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
    /// Accumulative pigment deposit per dab: 100 uses peak-coverage strokes;
    /// lower values softly build pigment toward `opacity` without lifting the pen.
    pub flow: u8,
    /// Wet canvas pickup and mixing: 0 is dry ink, higher values pull and blend
    /// underlying paint on the active layer. `Tip::Blender` smudges without adding ink.
    pub wet: u8,
    pub hardness: u8,
    /// Pressure sensitivity for brush diameter.
    pub sensitivity: u8,
    /// Independent pressure sensitivity for brush opacity/flow.
    pub opacity_pressure: u8,
    pub grain: u8,
    /// Stylus tilt side-shading: stretches and softens the footprint along azimuth.
    pub tilt_shading: u8,
    /// Stroke speed taper: fast sweeps narrow the tip and dry grainy marks.
    pub velocity_taper: u8,
    /// Seeded position, size and angle scatter per dab.
    pub scatter: u8,
    /// Subtle warm/cool hue and value variation per dab for organic brushwork.
    pub jitter: u8,
    /// Tip roundness percentage (15–100%). Lower values flatten the tip into a chisel or ellipse.
    pub roundness: u8,
    /// Fixed tip angle in degrees (1–180°). `0` follows stroke direction and stylus azimuth.
    pub angle: u16,
    /// Watercolor pigment-pooling border (0–100%): concentrates darker pigment along the outer stroke rim.
    pub edge_pool: u8,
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
            flow: 100,
            wet: 0,
            hardness: 100,
            sensitivity: 70,
            opacity_pressure: 0,
            grain: 0,
            tilt_shading: 0,
            velocity_taper: 0,
            scatter: 0,
            jitter: 0,
            roundness: 100,
            angle: 0,
            edge_pool: 0,
            quality: Quality::Balanced,
            smoothing: 0,
        }
    }
}

/// Real-time stylus dynamics accompanying a pointer position and pressure.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stylus {
    /// Tilt from vertical: 0.0 is upright, 1.0 is flat against the tablet.
    pub tilt: f64,
    /// Orientation angle in radians (0 along +x, π/2 along +y).
    pub azimuth: f64,
    /// Stroke speed in logical pixels per millisecond.
    pub velocity: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub position: Point,
    pub pressure: f64,
    pub tilt: f64,
    pub azimuth: f64,
    pub velocity: f64,
}

impl Sample {
    pub fn at(position: Point, pressure: f64) -> Self {
        Self {
            position,
            pressure,
            tilt: 0.,
            azimuth: 0.,
            velocity: 0.,
        }
    }

    pub fn with_stylus(position: Point, pressure: f64, stylus: Stylus) -> Self {
        Self {
            position,
            pressure,
            tilt: stylus.tilt,
            azimuth: stylus.azimuth,
            velocity: stylus.velocity,
        }
    }

    /// Smooth pen jitter with bounded lag. Long moves and pen-up reach the real tip.
    pub fn stabilized(self, last: Self, strength: u8, view_scale: f64) -> Self {
        if strength == 0 {
            return self;
        }
        let amount = strength as f64 / 100.;
        // Size the lag in screen pixels, independent of document resolution.
        // Quick sweeps catch up progressively. Slow inking rejects small reversals.
        let distance = self.position.distance(last.position) * view_scale;
        let alpha = 1. - 0.94 * amount / (1. + distance / 14.);
        let response = alpha.max(0.55);
        Self {
            position: last.position.lerp(self.position, alpha),
            pressure: last.pressure + (self.pressure - last.pressure) * response,
            tilt: last.tilt + (self.tilt - last.tilt) * response,
            azimuth: lerp_angle(last.azimuth, self.azimuth, response),
            velocity: last.velocity + (self.velocity - last.velocity) * 0.45,
        }
    }
}

fn lerp_angle(from: f64, to: f64, t: f64) -> f64 {
    let diff = (to - from + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
    from + diff * t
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

    pub fn is_wet(self) -> bool {
        self.wet > 0 || self.tip == Tip::Blender
    }

    pub fn uses_flow(self) -> bool {
        self.flow < 100 || self.is_wet() || self.jitter > 0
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
        let mut last = Sample::at(Point::ORIGIN, 0.6);
        for i in 1..=30 {
            let y = if i % 2 == 0 { 1.5 } else { -1.5 };
            let raw = Sample::at(Point::new(f64::from(i) / zoom, y / zoom), 0.6);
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
