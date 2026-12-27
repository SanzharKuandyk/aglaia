use std::f64::consts::FRAC_PI_4;

use xilem::kurbo::{Point, Rect};

use super::super::{Brush, Sample, Tip, ink::jitter_ink};
use super::{SpanStep, Stamp, StampStream};

#[test]
fn skipping_covered_interiors_preserves_the_full_stamp_mask() {
    let bounds = Rect::new(-64., -64., 64., 64.);
    for tip in [
        Tip::Round,
        Tip::Nib,
        Tip::Pencil,
        Tip::Wash,
        Tip::Pastel,
        Tip::Flat,
        Tip::Air,
        Tip::Bristle,
    ] {
        let brush = Brush {
            tip,
            diameter: 64,
            hardness: 88,
            opacity: 70,
            grain: 60,
            velocity_taper: 80,
            ..Brush::default()
        };
        let mut reference = vec![0u8; 128 * 128];
        let mut actual = reference.clone();
        let mut previous = None;
        let (sin, cos) = FRAC_PI_4.sin_cos();
        for (x, y, p, velocity) in [
            (-40., -51., 1., 2.2),
            (-37.5, -48., 1., 0.),
            (-23., -37., 1., 0.),
            (-23., -37., 0.4, 0.),
            (-10., -33., 0.4, 0.5),
            (13., -29., 0.4, 0.5),
            (46., 48., 1., 0.),
            (53., 54., 1., 2.),
            (53., 52.7, 1., 2.),
            (53., 56., 1., 0.),
            (48., 56., 1., 0.),
            (47.97, 55.99, 1., 0.),
            (16., 29., 1., 0.),
        ] {
            let point = Point::new(x, y);
            let stamp = Stamp::new(brush, brush.radius(p, velocity), p, 0., velocity, cos, sin);
            let add = |mask: &mut [u8], y: i32, x: i32, values: &[u8]| {
                let start = ((y + 64) * 128 + x + 64) as usize;
                for (dst, &src) in mask[start..].iter_mut().zip(values) {
                    *dst = (*dst).max(src);
                }
            };
            let last = previous.and_then(|previous| stamp.matching_previous_center(previous));
            stamp.rows(point, last, bounds, &mut |y, x, v| {
                add(&mut actual, y, x, v)
            });
            for y in -64..64 {
                for x in -64..64 {
                    let a =
                        stamp.coverage(x as f64 + 0.5 - point.x, y as f64 + 0.5 - point.y, x, y);
                    let i = ((y + 64) * 128 + x + 64) as usize;
                    reference[i] = reference[i].max(a);
                }
            }
            previous = stamp.previous_stamp(point);
        }
        assert_eq!(actual, reference, "tip {tip:?}");
    }
}

#[test]
fn pressure_changes_respect_dab_spacing() {
    let count_dabs = |brush: Brush, samples: &[Sample]| {
        let mut from = None;
        let mut stream = StampStream::default();
        for &to in samples {
            brush.spans(from, to, Rect::ZERO, &mut stream, |_| {});
            from = Some(to);
        }
        stream.dab_count()
    };
    let brush = Brush {
        diameter: 100,
        sensitivity: 0,
        ..Brush::default()
    };
    let samples: Vec<_> = (0..=12)
        .map(|x| {
            Sample::at(
                Point::new(f64::from(x), 0.),
                if x % 2 == 0 { 0.2 } else { 0.8 },
            )
        })
        .collect();
    assert_eq!(count_dabs(brush, &samples), 1);

    // The carry from a wide tip cannot cause a cluster of stamps at the
    // beginning of a segment when the tip's radius drops abruptly.
    let brush = Brush {
        sensitivity: 100,
        ..brush
    };
    let samples = [
        Sample::at(Point::ORIGIN, 1.),
        Sample::at(Point::new(12., 0.), 1.),
        Sample::at(Point::new(12.25, 0.), 0.01),
    ];
    assert_eq!(count_dabs(brush, &samples), 2);
}

#[test]
fn tilted_stamp_interpolation_crosses_the_azimuth_seam_without_spinning() {
    use std::f64::consts::PI;

    let brush = Brush {
        tip: Tip::Pencil,
        diameter: 24,
        tilt_shading: 100,
        ..Brush::default()
    };
    let from = Sample {
        azimuth: PI - 0.2,
        tilt: 0.85,
        ..Sample::at(Point::new(12., 40.), 1.)
    };
    let rows = |azimuth| {
        let to = Sample {
            azimuth,
            position: Point::new(48., 40.),
            ..from
        };
        let mut rows = Vec::new();
        brush.spans(
            Some(from),
            to,
            Rect::new(0., 0., 80., 80.),
            &mut StampStream::default(),
            |step| {
                if let SpanStep::Row { y, x, alpha } = step {
                    rows.push((y, x, alpha.to_vec()));
                }
            },
        );
        rows
    };
    let wrapped = rows(-PI + 0.2);
    let continuous = rows(PI + 0.2);
    assert_eq!(wrapped.len(), continuous.len());
    for ((y, x, alpha), (other_y, other_x, other_alpha)) in wrapped.iter().zip(&continuous) {
        assert_eq!((y, x, alpha.len()), (other_y, other_x, other_alpha.len()));
        assert!(
            alpha
                .iter()
                .zip(other_alpha)
                .all(|(a, b)| a.abs_diff(*b) <= 1)
        );
    }
}

#[test]
fn tilt_shading_stretches_footprint_and_velocity_tapers_radius() {
    let brush = Brush {
        tip: Tip::Pencil,
        diameter: 40,
        tilt_shading: 100,
        velocity_taper: 100,
        ..Brush::default()
    };
    assert!(brush.radius(1., 2.2) < brush.radius(1., 0.) * 0.55);
    let upright = Stamp::new(brush, 20., 1., 0., 0., 1., 0.);
    let normal_grip = Stamp::new(brush, 20., 1., 0.35, 0., 1., 0.);
    let tilted = Stamp::new(brush, 20., 1., 0.9, 0., 1., 0.);
    // Upright and normal sketching grips (~32° tilt) stay focused; flat side-tilt stretches.
    assert_eq!(upright.coverage(30., 0., 30, 0), 0);
    assert_eq!(normal_grip.coverage(30., 0., 30, 0), 0);
    assert!(tilted.coverage(30., 0., 30, 0) > 0);
}

#[test]
fn pencil_heightmap_leaves_clean_valleys_at_light_pressure_and_fills_under_firm_pressure() {
    let pencil = crate::brush::Shelf::default().active().brush;
    let light = Stamp::new(pencil, 20., 0.12, 0., 0., 1., 0.);
    let firm = Stamp::new(pencil, 20., 1.0, 0., 0., 1., 0.);
    let mut light_hits = 0usize;
    let mut light_valleys = 0usize;
    let mut firm_hits = 0usize;
    for y in -10..10 {
        for x in -10..10 {
            if light.coverage(f64::from(x), f64::from(y), x, y) > 0 {
                light_hits += 1;
            } else {
                light_valleys += 1;
            }
            if firm.coverage(f64::from(x), f64::from(y), x, y) > 0 {
                firm_hits += 1;
            }
        }
    }
    // Light pressure grazes paper peaks while leaving genuine zero-alpha valleys.
    assert!(light_hits > 20 && light_valleys > 20);
    // Firm pressure pushes graphite deeper into the tooth than light pressure.
    assert!(firm_hits > light_hits);
}

#[test]
fn flat_follows_stroke_direction_and_jitter_shifts_ink() {
    let flat = Brush {
        tip: Tip::Flat,
        diameter: 40,
        hardness: 100,
        ..Brush::default()
    };
    let horiz = Stamp::new(flat, 20., 1., 0., 0., 1., 0.);
    let vert = Stamp::new(flat, 20., 1., 0., 0., 0., 1.);
    // A horizontal stroke makes a thin bar along Y and wide along X, and vice versa.
    assert_eq!(horiz.coverage(15., 0., 15, 0), 0);
    assert!(horiz.coverage(0., 15., 0, 15) > 0);
    assert!(vert.coverage(15., 0., 15, 0) > 0);
    assert_eq!(vert.coverage(0., 15., 0, 15), 0);

    let base = [120, 140, 160, 255];
    let shifted = jitter_ink(base, 80, 42);
    assert_ne!(shifted, base);
    assert_eq!(shifted[3], 255);
}
