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
    // [size, opacity, hardness, sensitivity, grain, smoothing, flow, wet, op_pressure, tilt, vel, scatter, jitter]
    let presets: [(&str, Category, Tip, [u8; 13]); 44] = [
        (
            "Pencil",
            Pencils,
            Pencil,
            [8, 85, 62, 68, 68, 12, 82, 0, 45, 75, 15, 0, 0],
        ),
        (
            "Round",
            Paint,
            Round,
            [16, 100, 100, 70, 0, 0, 100, 0, 0, 0, 0, 0, 0],
        ),
        (
            "Ink nib",
            Ink,
            Nib,
            [12, 100, 100, 98, 0, 54, 100, 0, 0, 0, 35, 0, 0],
        ),
        (
            "Dry charcoal",
            Dry,
            Pencil,
            [33, 94, 88, 45, 97, 0, 75, 0, 50, 85, 40, 12, 0],
        ),
        (
            "Soft wash",
            Paint,
            Wash,
            [60, 45, 14, 60, 0, 12, 32, 24, 70, 0, 0, 0, 0],
        ),
        (
            "Fine liner",
            Ink,
            Round,
            [3, 100, 100, 10, 0, 45, 100, 0, 0, 0, 15, 0, 0],
        ),
        (
            "Ribbon",
            Ink,
            Nib,
            [38, 100, 100, 88, 0, 45, 100, 0, 0, 0, 25, 0, 0],
        ),
        (
            "Chalk",
            Dry,
            Pencil,
            [18, 87, 92, 30, 80, 5, 80, 0, 35, 75, 25, 14, 0],
        ),
        (
            "Glaze",
            Paint,
            Wash,
            [46, 30, 93, 16, 0, 0, 24, 18, 60, 0, 0, 0, 0],
        ),
        (
            "Contour",
            Ink,
            Nib,
            [6, 100, 95, 80, 0, 65, 100, 0, 0, 0, 25, 0, 0],
        ),
        (
            "Brush pen",
            Ink,
            Nib,
            [24, 98, 90, 94, 8, 38, 100, 0, 0, 0, 45, 0, 0],
        ),
        (
            "Hatching",
            Pencils,
            Pencil,
            [3, 74, 96, 45, 40, 4, 90, 0, 35, 45, 20, 0, 0],
        ),
        (
            "Pale graphite",
            Pencils,
            Pencil,
            [15, 50, 15, 50, 76, 10, 48, 0, 55, 85, 15, 0, 0],
        ),
        (
            "Block in",
            Paint,
            Flat,
            [48, 100, 96, 30, 4, 0, 100, 12, 0, 40, 0, 0, 0],
        ),
        (
            "Slanted edge",
            Paint,
            Flat,
            [24, 95, 90, 90, 9, 25, 92, 18, 25, 55, 15, 0, 0],
        ),
        (
            "Wet watercolor",
            Paint,
            Wash,
            [44, 72, 28, 55, 16, 14, 34, 64, 72, 20, 0, 0, 10],
        ),
        (
            "Opaque paint",
            Paint,
            Bristle,
            [36, 96, 74, 52, 18, 16, 68, 52, 42, 45, 15, 0, 14],
        ),
        (
            "Oil impasto",
            Paint,
            Bristle,
            [48, 100, 82, 40, 26, 10, 84, 76, 30, 50, 10, 6, 18],
        ),
        (
            "Gouache flat",
            Paint,
            Flat,
            [34, 96, 86, 48, 24, 12, 78, 38, 30, 55, 18, 0, 12],
        ),
        (
            "Soft blender",
            Paint,
            Blender,
            [42, 100, 24, 45, 0, 14, 78, 100, 55, 0, 0, 0, 0],
        ),
        (
            "Cel shadow",
            Tone,
            Round,
            [44, 42, 100, 30, 0, 24, 100, 0, 0, 0, 0, 0, 0],
        ),
        (
            "Soft shadow",
            Tone,
            Air,
            [86, 42, 6, 35, 0, 12, 26, 0, 75, 0, 0, 0, 0],
        ),
        (
            "Contact shade",
            Tone,
            Air,
            [24, 58, 22, 89, 5, 20, 44, 0, 72, 0, 0, 0, 0],
        ),
        (
            "Light bloom",
            Tone,
            Air,
            [100, 30, 0, 14, 0, 6, 22, 0, 70, 0, 0, 0, 0],
        ),
        (
            "Rim light",
            Tone,
            Nib,
            [9, 76, 80, 98, 0, 59, 100, 0, 0, 0, 35, 0, 0],
        ),
        (
            "Hair strands",
            Hair,
            Rake,
            [26, 94, 98, 90, 2, 48, 100, 0, 0, 0, 25, 0, 0],
        ),
        (
            "Loose strands",
            Hair,
            Rake,
            [48, 66, 66, 48, 12, 40, 100, 0, 0, 0, 20, 0, 0],
        ),
        (
            "Flyaways",
            Hair,
            Nib,
            [3, 90, 80, 94, 6, 58, 100, 0, 0, 0, 35, 0, 0],
        ),
        (
            "Hair sheen",
            Hair,
            Flat,
            [33, 55, 46, 88, 5, 32, 68, 28, 45, 40, 10, 0, 0],
        ),
        (
            "Lash flick",
            Ink,
            Flick,
            [9, 100, 100, 70, 0, 52, 100, 0, 0, 0, 30, 0, 0],
        ),
        (
            "Silhouette ink",
            Ink,
            Flick,
            [17, 100, 94, 56, 3, 66, 100, 0, 0, 0, 25, 0, 0],
        ),
        (
            "Velvet pencil",
            Pencils,
            Pencil,
            [14, 82, 82, 74, 87, 28, 76, 0, 50, 75, 15, 0, 0],
        ),
        (
            "Broken pastel",
            Dry,
            Pastel,
            [28, 89, 78, 43, 96, 12, 72, 14, 45, 70, 35, 22, 12],
        ),
        (
            "Dry gouache",
            Dry,
            Pastel,
            [52, 98, 92, 28, 62, 19, 86, 24, 30, 55, 28, 10, 14],
        ),
        (
            "Dry brush",
            Dry,
            Bristle,
            [40, 92, 86, 44, 78, 10, 72, 18, 45, 65, 55, 16, 10],
        ),
        (
            "Soft scumble",
            Dry,
            Pastel,
            [71, 51, 24, 51, 85, 22, 42, 16, 55, 65, 20, 26, 16],
        ),
        (
            "Dust glaze",
            Tone,
            Pastel,
            [88, 32, 19, 46, 78, 9, 28, 12, 65, 50, 15, 20, 12],
        ),
        (
            "Cut light",
            Tone,
            Flick,
            [14, 80, 92, 64, 18, 41, 100, 0, 0, 0, 30, 0, 0],
        ),
        (
            "Hair lock",
            Hair,
            Lock,
            [42, 100, 91, 86, 4, 57, 100, 0, 0, 0, 20, 0, 0],
        ),
        (
            "Silk threads",
            Hair,
            Silk,
            [27, 92, 96, 74, 3, 51, 100, 0, 0, 0, 25, 0, 0],
        ),
        (
            "Broken shine",
            Hair,
            Shine,
            [50, 78, 72, 82, 24, 42, 100, 0, 0, 0, 20, 0, 0],
        ),
        (
            "Frayed ends",
            Hair,
            Silk,
            [55, 80, 66, 92, 61, 39, 100, 0, 0, 0, 30, 0, 0],
        ),
        (
            "Drafting HB",
            Pencils,
            Pencil,
            [4, 96, 91, 55, 26, 36, 92, 0, 30, 60, 15, 0, 0],
        ),
        (
            "Soft lead",
            Pencils,
            Pencil,
            [20, 70, 42, 84, 72, 8, 62, 0, 55, 85, 10, 0, 0],
        ),
    ];
    presets
        .into_iter()
        .map(
            |(
                name,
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
