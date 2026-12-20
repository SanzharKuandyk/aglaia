use std::collections::HashSet;
use std::fs::File;

use crate::brush::Shelf;

use super::*;

#[test]
#[ignore = "writes a synthetic pencil and ink comparison"]
fn export_pencil_comparison() {
    use crate::{
        brush::{Sample, Stylus},
        workspace::export,
    };

    let shelf = Shelf::default();
    let mut sheet = Session::new(Document::new("Pencil comparison".into(), 800, 292).unwrap());
    for (column, name) in ["Pencil", "G-Pen"].into_iter().enumerate() {
        let preset = shelf
            .entries()
            .iter()
            .find(|recipe| recipe.name == name)
            .unwrap();
        for (row, diameter) in [6, 14, 28, 12].into_iter().enumerate() {
            sheet.brush = Brush {
                diameter,
                ink: [35, 35, 35, 255],
                ..preset.brush
            };
            let base = Point::new(35. + column as f64 * 400., 40. + row as f64 * 66.);
            for step in 0..=320 {
                let progress = f64::from(step) / 320.;
                let pressure = if row == 1 { 0.1 + 0.9 * progress } else { 0.65 };
                let sample = Sample::with_stylus(
                    base + (f64::from(step), 9. * (progress * TAU).sin()),
                    pressure,
                    Stylus {
                        tilt: if row == 2 { 0.82 } else { 0.2 },
                        azimuth: 1.2,
                        velocity: 0.4,
                    },
                );
                if step == 0 || (row == 3 && step == 160) {
                    if step != 0 {
                        sheet.input_sample(sample, true).unwrap();
                        sheet.finish_sample();
                    }
                    sheet.begin_sample(sample, 1.).unwrap();
                } else {
                    sheet.input_sample(sample, step == 320).unwrap();
                }
            }
            sheet.finish_sample();
        }
    }
    export::png(
        &sheet.document,
        false,
        File::create("target/insomnia-pencil-check.png").unwrap(),
    )
    .unwrap();
}

#[test]
fn distinct_library_samples() {
    let mut samples = HashSet::new();
    for recipe in Shelf::default().entries() {
        let doc = sample(recipe.brush);
        let pixels: Vec<_> = (0..doc.height)
            .flat_map(|y| (0..doc.width).map(move |x| (x, y)))
            .map(|(x, y)| doc.layers[0].pixel(x as i32, y as i32).unwrap_or_default()[3])
            .collect();

        assert!(pixels.iter().any(|v| *v > 0));
        assert!(samples.insert(pixels));
    }
}

#[test]
#[ignore = "regenerate the small Figma sample set explicitly"]
fn export_stroke_swatches() {
    for (id, recipe) in Shelf::default().entries().iter().enumerate() {
        let brush = Brush {
            ink: [232, 240, 242, 255],
            ..recipe.brush
        };
        let file = File::create(format!("target/insomnia-swatch-{id}.png")).unwrap();
        crate::workspace::export::png(&sample(brush), true, file).unwrap();
    }
}

fn pen_trial(brush: Brush) -> Document {
    let mut sheet = Session::new(Document::new("Line trial".into(), 884, 160).unwrap());
    sheet.brush = brush;
    // Sweep through a long arc and a sequence of short, curved hatching marks.
    for mark in 0..=7 {
        for i in 0..=180 {
            let t = f64::from(i) / 180.;
            let wave = (PI * t).sin();
            let jitter = (t * 209.).sin() * 0.64 + (t * 114.).sin() * 0.47;
            let at = if mark == 0 {
                Point::new(
                    44. + 442. * t,
                    116. - 79. * wave + 12. * t + 15. * (t * TAU).sin() + jitter,
                )
            } else {
                let n = f64::from(mark);
                Point::new(
                    544. + n * 40. - 68. * t + 13. * wave,
                    32. + 94. * t + 7. * n.sin() + jitter,
                )
            };
            let pressure = (wave.powf(0.7) * (1. - 0.06 * f64::from(mark))).max(0.04);
            if i == 0 {
                sheet.begin_at_scale(at, pressure, 0.5).unwrap()
            } else {
                sheet.input(at, pressure, i == 180).unwrap()
            }
        }
        sheet.finish_sample();
    }
    sheet.document
}

#[test]
#[ignore = "regenerate the Figma pressure pad comparisons explicitly"]
fn export_pen_trials() {
    for (id, recipe) in Shelf::default().entries().iter().enumerate() {
        if !matches!(id, 2 | 24 | 26 | 27 | 32 | 33 | 34) {
            continue;
        }
        let brush = Brush {
            ink: [232, 240, 242, 255],
            ..recipe.brush
        };
        let file = File::create(format!("target/insomnia-trial-{id}.png")).unwrap();
        crate::workspace::export::png(&pen_trial(brush), true, file).unwrap();
    }
}
