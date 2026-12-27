use std::f64::consts::{FRAC_PI_2, TAU};

use xilem::kurbo::{Point, Rect};

const QUADRANTS: usize = 4;
const MIN_SEGMENTS_PER_QUADRANT: usize = 3;

fn segment_count(radius: f64, error_px: f64) -> usize {
    // At the midpoint of a chord the gap to a circle is
    // radius * (1 - cos(half_angle)). Solve for the largest safe step.
    // Compressing one axis to form an ellipse cannot increase that gap.
    let half_angle = (1. - error_px / radius).acos();
    let step = 2. * half_angle;
    let per_quadrant = (FRAC_PI_2 / step).ceil() as usize;

    // Include all four extrema and keep even tiny ellipses round.
    QUADRANTS * per_quadrant.max(MIN_SEGMENTS_PER_QUADRANT)
}

pub(super) fn outline(bounds: Rect, error_px: f64) -> Vec<Point> {
    let center = bounds.center();
    let radius_x = bounds.width() / 2.;
    let radius_y = bounds.height() / 2.;
    let segments = segment_count(radius_x.max(radius_y), error_px);
    let angle_step = TAU / segments as f64;
    let mut points = Vec::with_capacity(segments + 1);
    for index in 0..segments {
        let (sin, cos) = (index as f64 * angle_step).sin_cos();
        points.push(center + (radius_x * cos, radius_y * sin));
    }
    points.push(points[0]);
    points
}

#[test]
fn tolerance_bounds_chord_error_and_preserves_extrema() {
    let radius = 120.;
    for tolerance in [0.01, 0.25, 0.5] {
        let segments = segment_count(radius, tolerance);
        let gap = radius * (1. - (TAU / segments as f64 / 2.).cos());
        assert!(gap <= tolerance);
        assert_eq!(segments % QUADRANTS, 0);
    }
    assert!(segment_count(radius, 0.01) > segment_count(radius, 0.5));
}
