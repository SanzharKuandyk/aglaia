//! Named recipe values are independent of the artist's current ink.
use crate::config::TOOL_DIAMETER;

use super::{Brush, Category, Tip, catalog};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub category: Category,
    pub name: String,
    pub brush: Brush,
}

impl Recipe {
    pub fn new(name: &str, brush: Brush) -> Result<Self, &'static str> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
            return Err("Enter a brush name of 1–24 characters.");
        }
        if !TOOL_DIAMETER.contains(&brush.diameter)
            || !(1..=100).contains(&brush.opacity)
            || brush.smoothing > 100
            || brush.grain > 100
            || brush.sensitivity > 100
            || brush.hardness > 100
        {
            return Err("Invalid brush settings.");
        }
        Ok(Self {
            category: Category::Custom,
            name: name.into(),
            brush: Brush {
                ink: Brush::default().ink,
                ..brush
            },
        })
    }

    /// Plain-English use-case description for hover tooltips.
    pub fn description(&self) -> String {
        if let Some(note) = catalog::description(&self.name) {
            return note.to_owned();
        }
        let kind = match self.brush.tip {
            Tip::Blender => "Custom smudge blender — softens & pulls existing paint",
            Tip::Bristle if self.brush.wet > 0 => {
                "Custom wet bristle paint — blends with textured strokes"
            }
            Tip::Bristle => "Custom dry bristle brush — textured painterly strokes",
            Tip::Flat if self.brush.wet > 0 => {
                "Custom wet chisel flat — painterly planes & blending"
            }
            Tip::Flat => "Custom direction-following flat brush",
            Tip::Nib => "Custom tapered ink nib for expressive linework",
            Tip::Pencil => "Custom textured pencil for sketching and shading",
            Tip::Wash if self.brush.wet > 0 => {
                "Custom wet watercolor — melts & mixes colors on canvas"
            }
            Tip::Wash => "Custom translucent wash brush for smooth glazing",
            Tip::Air => "Custom soft airbrush for smooth tonal transitions",
            Tip::Pastel => "Custom dry textured pastel brush",
            Tip::Rake | Tip::Lock | Tip::Silk | Tip::Shine => {
                "Custom multi-strand ribbon brush for hair & fibers"
            }
            Tip::OutlineLock => {
                "Custom two-color outlined lock ribbon using primary & secondary ink"
            }
            Tip::ShadeRibbon => {
                "Custom two-color shaded ribbon grading from primary to secondary ink"
            }
            Tip::Wedge => "Custom asymmetric wedge brush — crisp one side, feathered on the other",
            Tip::Flick => "Custom dual-tapered flick brush for sharp accents",
            Tip::Round if self.brush.wet > 0 => "Custom wet round brush — paints and mixes color",
            Tip::Round => "Custom round brush",
        };
        kind.to_owned()
    }
}
