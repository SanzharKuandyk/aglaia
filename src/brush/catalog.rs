//! Starter tools are data. A named tool never changes the active ink.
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

// [size, opacity, hardness, sensitivity, grain, smoothing, flow, wet, op_pressure, tilt, vel, scatter, jitter]
const PRESETS: [(&str, &str, Category, Tip, [u8; 13]); 48] = {
    use Category::*;
    use Tip::*;
    [
        (
            "Pencil",
            "Everyday sketching pencil with paper tooth and tilt side-shading",
            Pencils,
            Pencil,
            [8, 85, 62, 68, 68, 12, 82, 0, 45, 75, 15, 0, 0],
        ),
        (
            "Round",
            "Clean opaque round for flatting, blocking shapes and crisp edges",
            Paint,
            Round,
            [16, 100, 100, 70, 0, 0, 100, 0, 0, 0, 0, 0, 0],
        ),
        (
            "Ink nib",
            "Expressive manga ink pen with wide pressure-controlled line weight",
            Ink,
            Nib,
            [12, 100, 100, 98, 0, 54, 100, 0, 0, 0, 35, 0, 0],
        ),
        (
            "G-Pen",
            "Classic anime/manga inking pen with snappy pressure & flick taper",
            Ink,
            Nib,
            [10, 100, 100, 96, 0, 48, 100, 0, 0, 0, 42, 0, 0],
        ),
        (
            "Maru Pen",
            "Ultra-fine mapping nib for eyelashes, eyes and tiny cloth details",
            Ink,
            Nib,
            [4, 100, 100, 98, 0, 56, 100, 0, 10, 0, 48, 0, 0],
        ),
        (
            "Smooth liner",
            "Buttery, responsive anime liner with clean tapered ends",
            Ink,
            Round,
            [9, 100, 92, 88, 0, 38, 100, 0, 14, 0, 34, 0, 0],
        ),
        (
            "Dry charcoal",
            "Heavy toothy charcoal for gestural silhouettes and tilt shading",
            Dry,
            Pencil,
            [33, 94, 88, 45, 97, 0, 75, 0, 50, 85, 40, 12, 0],
        ),
        (
            "Soft wash",
            "Translucent watercolor glaze that builds softly with repeated strokes",
            Paint,
            Wash,
            [60, 45, 14, 60, 0, 12, 32, 24, 70, 0, 0, 0, 0],
        ),
        (
            "Fine liner",
            "Steady technical pen with uniform width for clean mechanical lines",
            Ink,
            Round,
            [3, 100, 100, 10, 0, 45, 100, 0, 0, 0, 15, 0, 0],
        ),
        (
            "Ribbon",
            "Bold calligraphic nib for dramatic outer contours and heavy ink fills",
            Ink,
            Nib,
            [38, 100, 100, 88, 0, 45, 100, 0, 0, 0, 25, 0, 0],
        ),
        (
            "Chalk",
            "Textured dry chalk stick for dusty highlights and rough sketch tones",
            Dry,
            Pencil,
            [18, 87, 92, 30, 80, 5, 80, 0, 35, 75, 25, 14, 0],
        ),
        (
            "Glaze",
            "Crisp translucent marker wash for layering flat cel-style tints",
            Paint,
            Wash,
            [46, 30, 93, 16, 0, 0, 24, 18, 60, 0, 0, 0, 0],
        ),
        (
            "Contour",
            "Stabilized fine ink nib for clean inner lineart and facial features",
            Ink,
            Nib,
            [6, 100, 95, 80, 0, 65, 100, 0, 0, 0, 25, 0, 0],
        ),
        (
            "Brush pen",
            "Sumi-style ink brush with bold swells, quick flicks and light tooth",
            Ink,
            Nib,
            [24, 98, 90, 94, 8, 38, 100, 0, 0, 0, 45, 0, 0],
        ),
        (
            "Hatching",
            "Sharp 3 px graphite tip for cross-hatching and crisp sketch shading",
            Pencils,
            Pencil,
            [3, 74, 96, 45, 40, 4, 90, 0, 35, 45, 20, 0, 0],
        ),
        (
            "Pale graphite",
            "Light soft pencil for rough anatomy construction and underdrawings",
            Pencils,
            Pencil,
            [15, 50, 15, 50, 76, 10, 48, 0, 55, 85, 15, 0, 0],
        ),
        (
            "Block in",
            "Broad direction-following chisel flat for rapid silhouette blocking",
            Paint,
            Flat,
            [48, 100, 96, 30, 4, 0, 100, 12, 0, 40, 0, 0, 0],
        ),
        (
            "Slanted edge",
            "Responsive angled flat for graphic planes, armor facets and cloth",
            Paint,
            Flat,
            [24, 95, 90, 90, 9, 25, 92, 18, 25, 55, 15, 0, 0],
        ),
        (
            "Water blend",
            "Heavy pressure paints cleanly; light pressure melts & blends skin or hair",
            Paint,
            Wash,
            [38, 88, 38, 54, 0, 16, 48, 80, 62, 0, 0, 0, 0],
        ),
        (
            "Wet watercolor",
            "Soft wet pigment that mixes colors on canvas with light paper grain",
            Paint,
            Wash,
            [44, 72, 28, 55, 16, 14, 34, 64, 72, 20, 0, 0, 10],
        ),
        (
            "Opaque paint",
            "Painterly multi-bristle brush that blends while keeping crisp edges",
            Paint,
            Bristle,
            [36, 96, 74, 52, 18, 16, 68, 52, 42, 45, 15, 0, 14],
        ),
        (
            "Oil impasto",
            "Thick wet bristle paint with rich color pull and warm/cool jitter",
            Paint,
            Bristle,
            [48, 100, 82, 40, 26, 10, 84, 76, 30, 50, 10, 6, 18],
        ),
        (
            "Gouache flat",
            "Matte directional chisel brush for stylized painterly planes & folds",
            Paint,
            Flat,
            [34, 96, 86, 48, 24, 12, 78, 38, 30, 55, 18, 0, 12],
        ),
        (
            "Soft blender",
            "Pure wet smudge tool — softens and pulls paint without adding ink",
            Paint,
            Blender,
            [42, 100, 24, 45, 0, 14, 78, 100, 55, 0, 0, 0, 0],
        ),
        (
            "Cel shadow",
            "Hard-edged translucent round for clean anime cel-shading passes",
            Tone,
            Round,
            [44, 42, 100, 30, 0, 24, 100, 0, 0, 0, 0, 0, 0],
        ),
        (
            "Soft shadow",
            "Feathered airbrush for gradual skin gradients, blush and ambient shade",
            Tone,
            Air,
            [86, 42, 6, 35, 0, 12, 26, 0, 75, 0, 0, 0, 0],
        ),
        (
            "Contact shade",
            "Focused soft airbrush for ambient occlusion under bangs, chin & collar",
            Tone,
            Air,
            [24, 58, 22, 89, 5, 20, 44, 0, 72, 0, 0, 0, 0],
        ),
        (
            "Light bloom",
            "Ultra-soft wide glow airbrush — pair with Add (Glow) or Screen",
            Tone,
            Air,
            [100, 30, 0, 14, 0, 6, 22, 0, 70, 0, 0, 0, 0],
        ),
        (
            "Rim light",
            "Crisp tapered nib for sharp backlit highlights along hair & silhouettes",
            Tone,
            Nib,
            [9, 76, 80, 98, 0, 59, 100, 0, 0, 0, 35, 0, 0],
        ),
        (
            "Hair strands",
            "Fine multi-strand rake for sweeping parallel hair texture along locks",
            Hair,
            Rake,
            [26, 94, 98, 90, 2, 48, 100, 0, 32, 0, 25, 0, 0],
        ),
        (
            "Loose strands",
            "Soft airy hair rake for gentle wispy volume and secondary hair flow",
            Hair,
            Rake,
            [48, 66, 66, 48, 12, 40, 100, 0, 48, 0, 20, 0, 0],
        ),
        (
            "Flyaways",
            "Tiny razor-tapered nib for stray single hairs and floating tips",
            Hair,
            Nib,
            [3, 90, 80, 94, 6, 58, 100, 0, 22, 0, 35, 0, 0],
        ),
        (
            "Hair sheen",
            "Directional flat glaze for sweeping glossy specular bands across bangs",
            Hair,
            Flat,
            [33, 55, 46, 88, 5, 32, 68, 28, 45, 40, 10, 0, 0],
        ),
        (
            "Lash flick",
            "Both-end tapered flick brush for eyelashes, brows and sharp accents",
            Ink,
            Flick,
            [9, 100, 100, 70, 0, 52, 100, 0, 0, 0, 30, 0, 0],
        ),
        (
            "Silhouette ink",
            "Broad tapered ribbon for sweeping bold anime strokes and dark locks",
            Ink,
            Flick,
            [17, 100, 94, 56, 3, 66, 100, 0, 0, 0, 25, 0, 0],
        ),
        (
            "Velvet pencil",
            "Rich dark textured pencil for soft character sketches and warm lines",
            Pencils,
            Pencil,
            [14, 82, 82, 74, 87, 28, 76, 0, 50, 75, 15, 0, 0],
        ),
        (
            "Broken pastel",
            "Grainy pastel stick with organic scatter for painterly fabric & skies",
            Dry,
            Pastel,
            [28, 89, 78, 43, 96, 12, 72, 14, 45, 70, 35, 22, 12],
        ),
        (
            "Dry gouache",
            "Heavy dry-dragged gouache for opaque texture over flat color areas",
            Dry,
            Pastel,
            [52, 98, 92, 28, 62, 19, 86, 24, 30, 55, 28, 10, 14],
        ),
        (
            "Dry brush",
            "Brittle split-bristle brush that breaks up naturally on fast strokes",
            Dry,
            Bristle,
            [40, 92, 86, 44, 78, 10, 72, 18, 45, 65, 55, 16, 10],
        ),
        (
            "Soft scumble",
            "Airy scattered dry pastel for soft atmospheric fog and light texture",
            Dry,
            Pastel,
            [71, 51, 24, 51, 85, 22, 42, 16, 55, 65, 20, 26, 16],
        ),
        (
            "Dust glaze",
            "Wide hazy pastel wash for gentle atmospheric depth and cloth grain",
            Tone,
            Pastel,
            [88, 32, 19, 46, 78, 9, 28, 12, 65, 50, 15, 20, 12],
        ),
        (
            "Cut light",
            "Razor-tapered light flick for sharp anime highlight slivers",
            Tone,
            Flick,
            [14, 80, 92, 64, 18, 41, 100, 0, 25, 0, 30, 0, 0],
        ),
        (
            "Hair lock",
            "Dual-tapered hair clump ribbon with fine companion strands",
            Hair,
            Lock,
            [42, 100, 91, 86, 4, 57, 100, 0, 20, 0, 20, 0, 0],
        ),
        (
            "Silk threads",
            "Delicate dual-tapered silky strands for glossy anime hair flow",
            Hair,
            Silk,
            [27, 92, 96, 74, 3, 51, 100, 0, 35, 0, 25, 0, 0],
        ),
        (
            "Broken shine",
            "Split specular ribbon for anime hair rings — best on Add (Glow)",
            Hair,
            Shine,
            [50, 78, 72, 82, 24, 42, 100, 0, 30, 0, 20, 0, 0],
        ),
        (
            "Frayed ends",
            "Textured dual-tapered hair strands for tousled locks and fur tips",
            Hair,
            Silk,
            [55, 80, 66, 92, 61, 39, 100, 0, 38, 0, 30, 0, 0],
        ),
        (
            "Drafting HB",
            "Fine clean mechanical pencil for tight proportions and costume linework",
            Pencils,
            Pencil,
            [4, 96, 91, 55, 26, 36, 92, 0, 30, 60, 15, 0, 0],
        ),
        (
            "Soft lead",
            "Broad 6B-style shading pencil for soft tonal studies and tilt shading",
            Pencils,
            Pencil,
            [20, 70, 42, 84, 72, 8, 62, 0, 55, 85, 10, 0, 0],
        ),
    ]
};

pub fn description(name: &str) -> Option<&'static str> {
    PRESETS
        .iter()
        .find(|(preset, ..)| *preset == name)
        .map(|(_, note, ..)| *note)
}

pub fn starters() -> Vec<Recipe> {
    PRESETS
        .into_iter()
        .map(
            |(
                name,
                _,
                category,
                tip,
                [
                    size,
                    opacity,
                    hardness,
                    sensitivity,
                    grain,
                    smoothing,
                    flow,
                    wet,
                    opacity_pressure,
                    tilt_shading,
                    velocity_taper,
                    scatter,
                    jitter,
                ],
            )| {
                let brush = Brush {
                    tip,
                    diameter: u32::from(size),
                    opacity,
                    flow,
                    wet,
                    hardness,
                    sensitivity,
                    opacity_pressure,
                    grain,
                    tilt_shading,
                    velocity_taper,
                    scatter,
                    jitter,
                    smoothing,
                    quality: if category == Category::Ink {
                        Quality::Fine
                    } else {
                        Quality::Balanced
                    },
                    ..Brush::default()
                };
                Recipe {
                    category,
                    name: name.into(),
                    brush,
                }
            },
        )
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
