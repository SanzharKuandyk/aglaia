mod catalog;
mod dynamics;
mod ink;
mod input;
mod recipe;
mod ribbon;
mod shelf;
mod stamp;
mod storage;
mod texture;

pub use catalog::Category;
pub use dynamics::{tilt_shading_amount, tilt_shading_axes};
pub(crate) use ink::jitter_ink;
pub use ink::over;
use input::lerp_angle;
pub use input::{Sample, StrokeFilter, Stylus};
pub use recipe::Recipe;
pub(crate) use ribbon::Ribbon;
pub use shelf::Shelf;
pub use stamp::{
    BRISTLES, FLAT_MAJOR_RATIO, FLAT_MINOR_RATIO, WEDGE_ALONG_RATIO, WEDGE_HARD_OFFSET,
};
pub(crate) use stamp::{SpanStep, StampStream};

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
        catalog::DEFAULT_BRUSH
    }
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
        let base = catalog::for_tip(tip);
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
