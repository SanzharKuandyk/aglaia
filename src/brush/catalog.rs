//! Curated built-in brush presets. Each preset represents a distinct tip
//! geometry or paint dynamic; artists adjust size and opacity per session.

use super::{Brush, Quality, Recipe, Tip};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Ink,
    Pencils,
    Dry,
    Paint,
    Tone,
    Hair,
    Custom,
}

/// Self-documenting specification for one built-in starter brush.
struct Preset {
    name: &'static str,
    note: &'static str,
    category: Category,
    tip: Tip,
    size: u32,
    opacity: u8,
    hardness: u8,
    size_pressure: u8,
    grain: u8,
    smoothing: u8,
    flow: u8,
    wet: u8,
    opacity_pressure: u8,
    tilt_shading: u8,
    velocity_taper: u8,
    scatter: u8,
    jitter: u8,
    roundness: u8,
    edge_pool: u8,
}

impl Preset {
    const fn new(
        name: &'static str,
        note: &'static str,
        category: Category,
        tip: Tip,
        size: u32,
    ) -> Self {
        Self {
            name,
            note,
            category,
            tip,
            size,
            opacity: 100,
            hardness: 100,
            size_pressure: 70,
            grain: 0,
            smoothing: 0,
            flow: 100,
            wet: 0,
            opacity_pressure: 0,
            tilt_shading: 0,
            velocity_taper: 0,
            scatter: 0,
            jitter: 0,
            roundness: 100,
            edge_pool: 0,
        }
    }

    fn into_recipe(self) -> Recipe {
        let quality = if self.category == Category::Ink {
            Quality::Fine
        } else {
            Quality::Balanced
        };
        let brush = Brush {
            tip: self.tip,
            diameter: self.size,
            opacity: self.opacity,
            flow: self.flow,
            wet: self.wet,
            hardness: self.hardness,
            sensitivity: self.size_pressure,
            opacity_pressure: self.opacity_pressure,
            grain: self.grain,
            tilt_shading: self.tilt_shading,
            velocity_taper: self.velocity_taper,
            scatter: self.scatter,
            jitter: self.jitter,
            roundness: self.roundness,
            edge_pool: self.edge_pool,
            smoothing: self.smoothing,
            quality,
            ..Brush::default()
        };
        Recipe {
            category: self.category,
            name: self.name.into(),
            brush,
        }
    }
}

const PRESETS: [Preset; 29] = {
    use Category::*;
    use Tip::*;
    [
        // Pencils
        Preset {
            opacity: 90,
            hardness: 68,
            size_pressure: 86,
            grain: 58,
            smoothing: 10,
            flow: 30,
            opacity_pressure: 80,
            tilt_shading: 75,
            velocity_taper: 15,
            scatter: 3,
            roundness: 94,
            ..Preset::new(
                "Pencil",
                "Everyday sketching graphite with paper tooth and tilt side-shading",
                Pencils,
                Pencil,
                6,
            )
        },
        // Paint (index 1 kept as Round for predictable quick-slot defaults)
        Preset::new(
            "Round",
            "Clean opaque round for flatting, blocking shapes and crisp edges",
            Paint,
            Round,
            16,
        ),
        Preset {
            opacity: 82,
            hardness: 54,
            size_pressure: 82,
            grain: 76,
            smoothing: 8,
            flow: 58,
            opacity_pressure: 84,
            tilt_shading: 85,
            velocity_taper: 10,
            ..Preset::new(
                "Soft lead",
                "Broad 6B-style shading pencil for soft tonal studies and tilt shading",
                Pencils,
                Pencil,
                18,
            )
        },
        // Ink
        Preset {
            size_pressure: 96,
            smoothing: 48,
            velocity_taper: 42,
            ..Preset::new(
                "G-Pen",
                "Classic anime and manga inking nib with snappy pressure and flick taper",
                Ink,
                Nib,
                10,
            )
        },
        Preset {
            size_pressure: 98,
            smoothing: 56,
            opacity_pressure: 10,
            velocity_taper: 48,
            ..Preset::new(
                "Maru Pen",
                "Ultra-fine mapping nib for eyelashes, eyes and tiny cloth details",
                Ink,
                Nib,
                4,
            )
        },
        Preset {
            hardness: 92,
            size_pressure: 92,
            smoothing: 38,
            opacity_pressure: 28,
            velocity_taper: 34,
            ..Preset::new(
                "Smooth liner",
                "Buttery, responsive anime liner with clean tapered ends",
                Ink,
                Round,
                9,
            )
        },
        Preset {
            size_pressure: 10,
            smoothing: 45,
            velocity_taper: 15,
            ..Preset::new(
                "Fine liner",
                "Steady technical pen with uniform width for crisp mechanical lines",
                Ink,
                Round,
                3,
            )
        },
        Preset {
            opacity: 98,
            hardness: 90,
            size_pressure: 94,
            grain: 8,
            smoothing: 38,
            velocity_taper: 45,
            ..Preset::new(
                "Brush pen",
                "Sumi-style ink brush with bold swells, quick flicks and light tooth",
                Ink,
                Nib,
                24,
            )
        },
        Preset {
            size_pressure: 70,
            smoothing: 52,
            velocity_taper: 30,
            ..Preset::new(
                "Lash flick",
                "Both-end tapered flick ribbon for eyelashes, brows and sharp accents",
                Ink,
                Flick,
                9,
            )
        },
        // Paint (continued)
        Preset {
            opacity: 88,
            hardness: 38,
            size_pressure: 58,
            smoothing: 16,
            flow: 38,
            wet: 80,
            opacity_pressure: 78,
            ..Preset::new(
                "Water blend",
                "Heavy pressure paints cleanly; light pressure melts and blends skin or hair",
                Paint,
                Wash,
                38,
            )
        },
        Preset {
            opacity: 72,
            hardness: 28,
            size_pressure: 60,
            grain: 16,
            smoothing: 14,
            flow: 28,
            wet: 64,
            opacity_pressure: 84,
            tilt_shading: 20,
            jitter: 10,
            edge_pool: 45,
            ..Preset::new(
                "Wet watercolor",
                "Soft wet glaze with subtle pigment border and paper grain",
                Paint,
                Wash,
                44,
            )
        },
        Preset {
            opacity: 62,
            hardness: 74,
            size_pressure: 52,
            grain: 12,
            smoothing: 20,
            flow: 100,
            opacity_pressure: 55,
            edge_pool: 82,
            ..Preset::new(
                "Watercolor edge",
                "Translucent wash that pools darker pigment along the outer stroke rim",
                Paint,
                Wash,
                40,
            )
        },
        Preset {
            opacity: 96,
            hardness: 88,
            size_pressure: 76,
            smoothing: 44,
            velocity_taper: 20,
            ..Preset::new(
                "Shade ribbon",
                "Two-color tapered ribbon grading from primary to secondary ink across its width",
                Paint,
                ShadeRibbon,
                34,
            )
        },
        Preset {
            opacity: 96,
            hardness: 74,
            size_pressure: 58,
            grain: 18,
            smoothing: 16,
            flow: 58,
            wet: 52,
            opacity_pressure: 65,
            tilt_shading: 45,
            velocity_taper: 15,
            jitter: 14,
            ..Preset::new(
                "Opaque paint",
                "Painterly multi-bristle brush that blends softly while keeping crisp edges",
                Paint,
                Bristle,
                36,
            )
        },
        Preset {
            hardness: 82,
            size_pressure: 40,
            grain: 26,
            smoothing: 10,
            flow: 84,
            wet: 76,
            opacity_pressure: 30,
            tilt_shading: 50,
            velocity_taper: 10,
            scatter: 6,
            jitter: 18,
            ..Preset::new(
                "Oil impasto",
                "Thick wet bristle paint with heavy color pull and warm/cool jitter",
                Paint,
                Bristle,
                48,
            )
        },
        Preset {
            opacity: 96,
            hardness: 86,
            size_pressure: 54,
            grain: 24,
            smoothing: 12,
            flow: 65,
            wet: 38,
            opacity_pressure: 55,
            tilt_shading: 55,
            velocity_taper: 18,
            jitter: 12,
            ..Preset::new(
                "Gouache flat",
                "Direction-following chisel brush for stylized painterly planes and folds",
                Paint,
                Flat,
                34,
            )
        },
        Preset {
            hardness: 24,
            size_pressure: 45,
            smoothing: 14,
            flow: 78,
            wet: 100,
            opacity_pressure: 55,
            ..Preset::new(
                "Soft blender",
                "Pure smudge blender that softens and pulls paint without adding ink",
                Paint,
                Blender,
                42,
            )
        },
        // Shade / Tone
        Preset {
            opacity: 55,
            hardness: 6,
            size_pressure: 40,
            smoothing: 12,
            flow: 18,
            opacity_pressure: 90,
            ..Preset::new(
                "Soft airbrush",
                "Feathered airbrush for skin gradients, blush, ambient shade and glow",
                Tone,
                Air,
                76,
            )
        },
        Preset {
            opacity: 42,
            size_pressure: 30,
            smoothing: 24,
            ..Preset::new(
                "Cel shadow",
                "Hard-edged translucent round for clean anime cel-shading passes",
                Tone,
                Round,
                44,
            )
        },
        Preset {
            opacity: 80,
            hardness: 92,
            size_pressure: 64,
            grain: 18,
            smoothing: 41,
            opacity_pressure: 25,
            velocity_taper: 30,
            ..Preset::new(
                "Cut light",
                "Razor-tapered flick brush for sharp anime rim and highlight slivers",
                Tone,
                Flick,
                14,
            )
        },
        Preset {
            opacity: 76,
            hardness: 24,
            size_pressure: 56,
            smoothing: 18,
            flow: 54,
            opacity_pressure: 72,
            ..Preset::new(
                "Fold wedge",
                "Hard on one edge and feathered on the other for cloth wrinkles and cast shadows",
                Tone,
                Wedge,
                38,
            )
        },
        // Dry
        Preset {
            opacity: 94,
            hardness: 88,
            size_pressure: 60,
            grain: 97,
            flow: 55,
            opacity_pressure: 78,
            tilt_shading: 85,
            velocity_taper: 40,
            scatter: 12,
            ..Preset::new(
                "Charcoal",
                "Heavy toothy charcoal stick for gestural silhouettes and tilt shading",
                Dry,
                Pencil,
                33,
            )
        },
        Preset {
            opacity: 89,
            hardness: 78,
            size_pressure: 52,
            grain: 96,
            smoothing: 12,
            flow: 55,
            wet: 14,
            opacity_pressure: 72,
            tilt_shading: 70,
            velocity_taper: 35,
            scatter: 22,
            jitter: 12,
            ..Preset::new(
                "Pastel",
                "Grainy scattered pastel stick for painterly fabric texture and skies",
                Dry,
                Pastel,
                28,
            )
        },
        Preset {
            opacity: 92,
            hardness: 86,
            size_pressure: 54,
            grain: 78,
            smoothing: 10,
            flow: 58,
            wet: 18,
            opacity_pressure: 70,
            tilt_shading: 65,
            velocity_taper: 55,
            scatter: 16,
            jitter: 10,
            ..Preset::new(
                "Dry brush",
                "Split-bristle dry drag that breaks up organically on fast strokes",
                Dry,
                Bristle,
                40,
            )
        },
        // Hair
        Preset {
            hardness: 91,
            size_pressure: 86,
            grain: 4,
            smoothing: 57,
            opacity_pressure: 20,
            velocity_taper: 20,
            ..Preset::new(
                "Hair lock",
                "Dual-tapered hair clump ribbon with fine companion strands",
                Hair,
                Lock,
                42,
            )
        },
        Preset {
            opacity: 94,
            hardness: 98,
            size_pressure: 90,
            grain: 2,
            smoothing: 48,
            opacity_pressure: 32,
            velocity_taper: 25,
            ..Preset::new(
                "Hair strands",
                "Multi-strand rake for sweeping parallel hair flow along locks",
                Hair,
                Rake,
                26,
            )
        },
        Preset {
            opacity: 92,
            hardness: 96,
            size_pressure: 74,
            grain: 3,
            smoothing: 51,
            opacity_pressure: 35,
            velocity_taper: 25,
            ..Preset::new(
                "Silk threads",
                "Delicate dual-tapered silky strands for glossy anime hair flow",
                Hair,
                Silk,
                27,
            )
        },
        Preset {
            opacity: 98,
            hardness: 96,
            size_pressure: 86,
            smoothing: 54,
            velocity_taper: 20,
            ..Preset::new(
                "Outlined lock",
                "Two-color tapered hair lock — secondary ink fills center, primary inks both edges",
                Hair,
                OutlineLock,
                36,
            )
        },
        Preset {
            opacity: 78,
            hardness: 72,
            size_pressure: 82,
            grain: 24,
            smoothing: 42,
            opacity_pressure: 30,
            velocity_taper: 20,
            ..Preset::new(
                "Broken shine",
                "Split specular ribbon for anime hair rings — pair with Add (Glow)",
                Hair,
                Shine,
                50,
            )
        },
    ]
};

pub fn description(name: &str) -> Option<&'static str> {
    PRESETS
        .iter()
        .find(|preset| preset.name == name)
        .map(|preset| preset.note)
}

pub fn starters() -> Vec<Recipe> {
    PRESETS.into_iter().map(Preset::into_recipe).collect()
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
