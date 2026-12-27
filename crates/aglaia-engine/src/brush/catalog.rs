//! Curated built-in brush recipes, compiled from config/brushes.txt.
use crate::config::{Desktop, Profile};

use super::{Brush, Quality, Recipe, Tip};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Ink,
    Pencils,
    Dry,
    Paint,
    Tone,
    Hair,
    Custom,
}

struct Preset {
    name: &'static str,
    note: &'static str,
    category: Category,
    brush: Brush,
}

include!(concat!(env!("OUT_DIR"), "/brushes.rs"));

const _: () = assert!(PRESETS.len() >= Desktop::QUICK_BRUSH_SLOTS);

pub fn description(name: &str) -> Option<&'static str> {
    PRESETS
        .iter()
        .find(|preset| preset.name == name)
        .map(|preset| preset.note)
}

pub(super) fn for_tip(tip: Tip) -> Brush {
    PRESETS
        .iter()
        .find(|preset| preset.brush.tip == tip)
        .expect("every tip has a preset")
        .brush
}

pub fn starters() -> Vec<Recipe> {
    PRESETS
        .iter()
        .map(|preset| Recipe {
            category: preset.category,
            name: preset.name.into(),
            brush: preset.brush,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_starter_brush_has_a_use_case_description() {
        for recipe in starters() {
            let note = recipe.description();
            assert!(!note.trim().is_empty(), "missing note for {}", recipe.name);
        }
    }
}
