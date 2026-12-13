use super::*;

#[test]
fn distinct_library_samples() {
    let mut samples = std::collections::HashSet::new();
    for recipe in crate::brush::Shelf::default().entries() {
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
    for (id, recipe) in crate::brush::Shelf::default().entries().iter().enumerate() {
        let brush = Brush {
            ink: [232, 240, 242, 255],
            ..recipe.brush
        };
        let file = std::fs::File::create(format!("target/insomnia-swatch-{id}.png")).unwrap();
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
            let wave = (std::f64::consts::PI * t).sin();
            let jitter = (t * 209.).sin() * 0.64 + (t * 114.).sin() * 0.47;
            let at = if mark == 0 {
                Point::new(
                    44. + 442. * t,
                    116. - 79. * wave + 12. * t + 15. * (t * std::f64::consts::TAU).sin() + jitter,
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
    for (id, recipe) in crate::brush::Shelf::default().entries().iter().enumerate() {
        if !matches!(id, 2 | 24 | 26 | 27 | 32 | 33 | 34) {
            continue;
        }
        let brush = Brush {
            ink: [232, 240, 242, 255],
            ..recipe.brush
        };
        let file = std::fs::File::create(format!("target/insomnia-trial-{id}.png")).unwrap();
        crate::workspace::export::png(&pen_trial(brush), true, file).unwrap();
    }
}
