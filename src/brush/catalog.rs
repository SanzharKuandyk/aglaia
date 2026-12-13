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

pub fn starters() -> Vec<Recipe> {
    use Category::*;
    use Tip::*;
    // Size, opacity, hardness, pressure response, tooth, smoothing.
    let presets = [
        ("Graphite", Pencils, Pencil, [8, 85, 62, 68, 68, 12]),
        ("Round", Paint, Round, [16, 100, 100, 70, 0, 0]),
        ("Ink nib", Ink, Nib, [12, 100, 100, 98, 0, 54]),
        ("Dry charcoal", Dry, Pencil, [33, 94, 88, 45, 97, 0]),
        ("Soft wash", Paint, Wash, [60, 38, 14, 60, 0, 12]),
        ("Fine liner", Ink, Round, [3, 100, 100, 10, 0, 45]),
        ("Ribbon", Ink, Nib, [38, 100, 100, 88, 0, 45]),
        ("Chalk", Dry, Pencil, [18, 87, 92, 30, 80, 5]),
        ("Glaze", Paint, Wash, [46, 24, 93, 16, 0, 0]),
        ("Contour", Ink, Nib, [6, 100, 95, 80, 0, 65]),
        ("Brush pen", Ink, Nib, [24, 98, 90, 94, 8, 38]),
        ("Hatching", Pencils, Pencil, [3, 74, 96, 45, 40, 4]),
        ("Pale graphite", Pencils, Pencil, [15, 50, 15, 50, 76, 10]),
        ("Block in", Paint, Flat, [48, 100, 96, 30, 4, 0]),
        ("Slanted edge", Paint, Flat, [24, 95, 90, 90, 9, 25]),
        ("Cel shadow", Tone, Round, [44, 42, 100, 30, 0, 24]),
        ("Soft shadow", Tone, Air, [86, 35, 6, 35, 0, 12]),
        ("Contact shade", Tone, Air, [24, 55, 22, 89, 5, 20]),
        ("Light bloom", Tone, Air, [100, 23, 0, 14, 0, 6]),
        ("Rim light", Tone, Nib, [9, 76, 80, 98, 0, 59]),
        ("Hair strands", Hair, Rake, [26, 94, 98, 90, 2, 48]),
        ("Loose strands", Hair, Rake, [48, 66, 66, 48, 12, 40]),
        ("Flyaways", Hair, Nib, [3, 90, 80, 94, 6, 58]),
        ("Hair sheen", Hair, Flat, [33, 55, 46, 88, 5, 32]),
        ("Lash flick", Ink, Flick, [9, 100, 100, 70, 0, 52]),
        ("Silhouette ink", Ink, Flick, [17, 100, 94, 56, 3, 66]),
        ("Velvet pencil", Pencils, Pencil, [14, 82, 82, 74, 87, 28]),
        ("Broken pastel", Dry, Pastel, [28, 89, 78, 43, 96, 12]),
        ("Dry gouache", Dry, Pastel, [52, 98, 92, 28, 62, 19]),
        ("Soft scumble", Dry, Pastel, [71, 51, 24, 51, 85, 22]),
        ("Dust glaze", Tone, Pastel, [88, 32, 19, 46, 78, 9]),
        ("Cut light", Tone, Flick, [14, 80, 92, 64, 18, 41]),
        ("Hair lock", Hair, Lock, [42, 100, 91, 86, 4, 57]),
        ("Silk threads", Hair, Silk, [27, 92, 96, 74, 3, 51]),
        ("Broken shine", Hair, Shine, [50, 78, 72, 82, 24, 42]),
        ("Frayed ends", Hair, Silk, [55, 80, 66, 92, 61, 39]),
        ("Drafting HB", Pencils, Pencil, [4, 96, 91, 55, 26, 36]),
        ("Soft lead", Pencils, Pencil, [20, 70, 42, 84, 72, 8]),
    ];
    presets
        .into_iter()
        .map(
            |(name, category, tip, [size, opacity, hardness, sensitivity, grain, smoothing])| {
                let brush = Brush {
                    tip,
                    diameter: u32::from(size),
                    opacity,
                    hardness,
                    sensitivity,
                    grain,
                    smoothing,
                    quality: if category == Ink {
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
