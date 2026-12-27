use xilem::kurbo::{Point, Rect};

use super::super::{Brush, Sample, Tip};
use super::Ribbon;
use super::tail::Tail;

#[test]
fn parallel_tail_bands_match_serial_for_curves_and_crossings() {
    let bounds = Rect::new(0., 0., 640., 640.);
    for tip in [
        Tip::Lock,
        Tip::Silk,
        Tip::Flick,
        Tip::Shine,
        Tip::OutlineLock,
        Tip::ShadeRibbon,
    ] {
        let brush = Brush {
            tip,
            diameter: 280,
            grain: 20,
            opacity_pressure: 70,
            ..Brush::default()
        };
        let mut ribbon = Ribbon::default();
        for (x, y, pressure) in [
            (120., 100., 0.8),
            (400., 250., 0.4),
            (170., 410., 0.9),
            (350., 160., 1.),
            (375., 200., 0.7),
            (340., 240., 0.8),
        ] {
            let sample = Sample::at((x, y).into(), pressure);
            if tip.dual_color() {
                ribbon
                    .extend_dual(brush, sample, bounds, &mut |_, _, _| {})
                    .unwrap();
            } else {
                ribbon
                    .extend(brush, sample, bounds, &mut |_, _, _| {})
                    .unwrap();
            }
        }
        let end = ribbon.last.unwrap();
        let serial = Tail::render_bands(&ribbon, brush, bounds, end.length, 1);
        let parallel = Tail::render_bands(&ribbon, brush, bounds, end.length, 4);
        let uncapped = Tail::render_bands(&ribbon, brush, bounds, f64::INFINITY, 1);
        let tight = ribbon.tail(brush, bounds).unwrap();
        let reach = super::fade_length(brush) + brush.diameter as f64 * 0.5 + 3.;
        let broad = Rect::from_center_size(end.sample.position, (2. * reach, 2. * reach))
            .expand()
            .intersect(bounds);
        for y in 0..640 {
            for x in 0..640 {
                assert_eq!(
                    serial.coverage(x, y),
                    parallel.coverage(x, y),
                    "{tip:?} at {x},{y}"
                );
                assert_eq!(
                    serial.color_mix(x, y),
                    parallel.color_mix(x, y),
                    "{tip:?} at {x},{y}"
                );
                let point = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
                if tight.area.contains(point) {
                    assert_eq!(tight.coverage(x, y), serial.coverage(x, y));
                    assert_eq!(tight.color_mix(x, y), serial.color_mix(x, y));
                } else if broad.contains(point) {
                    assert_eq!(
                        uncapped.coverage(x, y),
                        serial.coverage(x, y),
                        "{tip:?} outside tail at {x},{y}"
                    );
                    assert_eq!(
                        uncapped.color_mix(x, y),
                        serial.color_mix(x, y),
                        "{tip:?} outside tail at {x},{y}"
                    );
                }
            }
        }
    }
}

#[test]
fn smooth_bends_curve_outside_straight_chord() {
    let brush = Brush {
        tip: Tip::Flick,
        diameter: 8,
        ..Brush::default()
    };
    let bounds = Rect::new(0., 0., 128., 128.);
    let mut ribbon = Ribbon::default();
    let mut grid = [0u8; 128 * 128];
    let mut paint = |y: i32, x: i32, row: &[u8]| {
        for (i, &v) in row.iter().enumerate() {
            let idx = y as usize * 128 + (x as usize + i);
            grid[idx] = grid[idx].max(v);
        }
    };
    ribbon
        .extend(brush, Sample::at((16., 40.).into(), 1.), bounds, &mut paint)
        .unwrap();
    ribbon
        .extend(brush, Sample::at((56., 40.).into(), 1.), bounds, &mut paint)
        .unwrap();
    ribbon
        .extend(brush, Sample::at((88., 72.).into(), 1.), bounds, &mut paint)
        .unwrap();
    // Along the curved arc from (56,40) -> (88,72), incoming horizontal tangent
    // keeps the stroke above the straight diagonal midpoint (72, 56).
    let straight_top = grid[49 * 128 + 72];
    let straight_bottom = grid[63 * 128 + 72];
    assert!(
        straight_top > straight_bottom,
        "expected Hermite curve to bow toward incoming tangent: top={straight_top}, bottom={straight_bottom}"
    );
}

#[test]
fn hair_lock_merges_at_heavy_pressure_and_splits_at_light_pressure() {
    let brush = Brush {
        tip: Tip::Lock,
        diameter: 80,
        sensitivity: 0,
        opacity: 100,
        opacity_pressure: 0,
        hardness: 96,
        grain: 0,
        ..Brush::default()
    };
    let bounds = Rect::new(0., 0., 256., 256.);
    let render_cross_section = |pressure: f64| -> Vec<u8> {
        let mut ribbon = Ribbon::default();
        let mut grid = vec![0u8; 256 * 256];
        let mut paint = |y: i32, x: i32, row: &[u8]| {
            for (i, &v) in row.iter().enumerate() {
                let idx = y as usize * 256 + (x as usize + i);
                grid[idx] = grid[idx].max(v);
            }
        };
        for x in [20., 80., 140., 200.] {
            ribbon
                .extend(
                    brush,
                    Sample::at((x, 128.).into(), pressure),
                    bounds,
                    &mut paint,
                )
                .unwrap();
        }
        (80..176).map(|y| grid[y * 256 + 110]).collect()
    };

    let heavy = render_cross_section(1.0);
    let light = render_cross_section(0.05);
    // Count separated opaque fiber peaks along the cross-section.
    let count_bands = |slice: &[u8]| slice.windows(2).filter(|w| w[0] < 64 && w[1] >= 64).count();
    let heavy_solid = heavy.iter().filter(|&&v| v >= 200).count();
    let light_solid = light.iter().filter(|&&v| v >= 200).count();
    assert!(
        count_bands(&light) > count_bands(&heavy),
        "light pressure should split into more separated wisps than heavy pressure"
    );
    assert!(
        heavy_solid > light_solid,
        "heavy pressure should fill a fuller unified clump ({heavy_solid} vs {light_solid})"
    );
}
