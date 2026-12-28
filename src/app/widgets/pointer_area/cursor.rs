use std::f64::consts::{FRAC_PI_4, TAU};

use xilem::Color;
use xilem::kurbo::{
    Affine, BezPath, Circle, Ellipse, Point, Rect, RoundedRect, Shape, Stroke, Vec2,
};
use xilem::masonry::core::CursorIcon;
use xilem::masonry::imaging::{PaintSink, Painter};

use crate::app::widgets::handles::Handles;
use crate::brush::{
    BRISTLES, Brush, FLAT_MAJOR_RATIO, FLAT_MINOR_RATIO, Tip, WEDGE_ALONG_RATIO, WEDGE_HARD_OFFSET,
    tilt_shading_amount, tilt_shading_axes,
};
use crate::editor::Selection;

// Keep ultra-fine tips legible even when zoomed far out (and with the OS
// crosshair hidden) by clamping the drawn ring to a visible minimum radius.
const MIN_VISIBLE_RADIUS: f64 = 3.0;
const DETAIL_SHAPE_MIN_RADIUS: f64 = 5.5;
const CENTER_DOT_THRESHOLD: f64 = 9.;
const OUTER_STROKE: f64 = 2.0;

// Deterministic organic facet radii for dry pastel/chalk outlines.
const PASTEL_FACETS: [f64; 14] = [
    1.00, 0.91, 1.03, 0.88, 0.96, 1.04, 0.90, 0.98, 0.86, 1.02, 0.93, 0.99, 0.89, 0.95,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TipOutline {
    pub tip: Tip,
    pub radius: f64,
    pub roundness: f64,
    pub fixed_angle: Option<f64>,
    pub tilt_shading: f64,
    pub shape_mode: bool,
    pub show_dot: bool,
}

impl TipOutline {
    pub fn from_brush(
        brush: Brush,
        radius: f64,
        canvas_angle: f64,
        shape_mode: bool,
        show_dot: bool,
    ) -> Self {
        Self {
            tip: brush.tip,
            radius,
            roundness: (f64::from(brush.roundness) / 100.).clamp(0.15, 1.),
            fixed_angle: (brush.angle > 0)
                .then(|| f64::from(brush.angle).to_radians() + canvas_angle),
            tilt_shading: f64::from(brush.tilt_shading) / 100.,
            shape_mode,
            show_dot,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PointerCursor {
    Brush {
        outline: TipOutline,
        preview_center: bool,
    },
    Eraser {
        radius: f64,
        accent: Color,
        show_dot: bool,
        preview_center: bool,
    },
    Icon(CursorIcon),
    Transform(Handles),
    /// Active or moving selection mask mapped from viewport into mask space:
    /// hovering inside the exact polygon shows `Move`; outside shows `outside`.
    Selection {
        selection: Selection,
        inverse: Affine,
        outside: CursorIcon,
    },
}

impl PointerCursor {
    pub(super) fn icon(&self, pressed: bool) -> CursorIcon {
        match self {
            Self::Icon(CursorIcon::Grab) if pressed => CursorIcon::Grabbing,
            Self::Icon(icon) => *icon,
            Self::Transform(_) => CursorIcon::Default,
            Self::Selection { outside, .. } => *outside,
            Self::Brush { .. } | Self::Eraser { .. } => CursorIcon::Crosshair,
        }
    }

    pub(super) fn has_footprint(&self) -> bool {
        matches!(self, Self::Brush { .. } | Self::Eraser { .. })
    }

    pub(super) fn preview_at_center(&self) -> bool {
        matches!(
            self,
            Self::Brush {
                preview_center: true,
                ..
            } | Self::Eraser {
                preview_center: true,
                ..
            }
        )
    }

    pub(super) fn paint(
        &self,
        painter: &mut Painter<'_>,
        bounds: Rect,
        center: Point,
        travel_angle: f64,
        tilt: f64,
        azimuth: f64,
    ) {
        painter.push_fill_clip(bounds);
        match self {
            Self::Brush { outline, .. } => {
                let angle =
                    outline
                        .fixed_angle
                        .unwrap_or(if tilt > 0.08 { azimuth } else { travel_angle });
                draw_tip_outline(painter, center, *outline, angle, tilt, Color::WHITE, 1.15);
            }
            Self::Eraser {
                radius,
                accent,
                show_dot,
                ..
            } => {
                let outline = TipOutline {
                    tip: Tip::Round,
                    radius: *radius,
                    roundness: 1.,
                    fixed_angle: None,
                    tilt_shading: 0.,
                    shape_mode: false,
                    show_dot: *show_dot,
                };
                draw_tip_outline(painter, center, outline, FRAC_PI_4, 0., *accent, 1.45);
            }
            Self::Transform(_) | Self::Selection { .. } | Self::Icon(_) => {}
        }
        painter.pop_clip();
    }
}

/// Paint a crisp double-contrast brush tip outline centered at `center`.
/// Shared between the live canvas cursor and the Brush Studio tip preview.
pub fn draw_tip_outline<S: PaintSink + ?Sized>(
    painter: &mut Painter<'_, S>,
    center: Point,
    outline: TipOutline,
    angle: f64,
    tilt: f64,
    accent: Color,
    inner_width: f64,
) {
    let fine = outline.radius < MIN_VISIBLE_RADIUS;
    let r = outline.radius.max(MIN_VISIBLE_RADIUS);
    let outer = Color::from_rgba8(0, 0, 0, if fine { 160 } else { 208 });
    let inner = if fine {
        accent.with_alpha(0.84)
    } else {
        accent
    };
    let outer_stroke = Stroke::new(outline_stroke(inner_width));
    let inner_stroke = Stroke::new(inner_width);

    let stroke_path = |painter: &mut Painter<'_, S>, path: &BezPath, xf: Affine| {
        painter
            .stroke(path, &outer_stroke, outer)
            .transform(xf)
            .draw();
        painter
            .stroke(path, &inner_stroke, inner)
            .transform(xf)
            .draw();
    };

    let use_shape = outline.shape_mode
        && (outline.radius >= DETAIL_SHAPE_MIN_RADIUS || outline.tip == Tip::Pencil);
    let xf = Affine::translate(center.to_vec2()) * Affine::rotate(angle);

    if use_shape {
        match outline.tip {
            Tip::Flat => {
                let half_along = (r * FLAT_MINOR_RATIO * outline.roundness).max(1.8);
                let half_across = (r * FLAT_MAJOR_RATIO).max(2.5);
                let corner = (half_along * 0.26).min(3.5);
                let rect =
                    RoundedRect::new(-half_along, -half_across, half_along, half_across, corner);
                painter
                    .stroke(rect, &outer_stroke, outer)
                    .transform(xf)
                    .draw();
                painter
                    .stroke(rect, &inner_stroke, inner)
                    .transform(xf)
                    .draw();
            }
            Tip::Wedge => {
                // D-shaped wedge outline: crisp flat line on the hard edge (+across),
                // soft curved arc on the feathered side (-across).
                let path = wedge_outline(r, outline.roundness);
                stroke_path(painter, &path, xf);
            }
            Tip::OutlineLock => {
                let outer_lock = almond_outline(r, 0.56 * outline.roundness);
                let inner_lock = almond_outline(r * 0.72, 0.56 * outline.roundness);
                stroke_path(painter, &outer_lock, xf);
                stroke_path(painter, &inner_lock, xf);
            }
            Tip::ShadeRibbon => {
                let path = almond_outline(r, 0.48 * outline.roundness);
                stroke_path(painter, &path, xf);
            }
            Tip::Bristle => {
                let path = bristle_silhouette(r, outline.roundness);
                stroke_path(painter, &path, xf);
            }
            Tip::Rake => {
                let path = rake_tines(r, outline.roundness);
                stroke_path(painter, &path, xf);
            }
            Tip::Lock => {
                let path = almond_outline(r, 0.56 * outline.roundness);
                stroke_path(painter, &path, xf);
            }
            Tip::Silk => {
                let path = almond_outline(r, 0.34 * outline.roundness);
                stroke_path(painter, &path, xf);
            }
            Tip::Pastel => {
                let path = pastel_outline(r, outline.roundness);
                stroke_path(painter, &path, xf);
            }
            _ => {
                draw_round_or_ellipse(
                    painter,
                    center,
                    r,
                    outline,
                    angle,
                    tilt,
                    &outer_stroke,
                    &inner_stroke,
                    outer,
                    inner,
                );
            }
        }
    } else {
        let ring = Circle::new(center, r);
        painter.stroke(ring, &outer_stroke, outer).draw();
        painter.stroke(ring, &inner_stroke, inner).draw();
    }

    if outline.show_dot && outline.radius >= CENTER_DOT_THRESHOLD {
        painter.fill(Circle::new(center, 2.0), outer).draw();
        painter.fill(Circle::new(center, 1.1), inner).draw();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_round_or_ellipse<S: PaintSink + ?Sized>(
    painter: &mut Painter<'_, S>,
    center: Point,
    r: f64,
    outline: TipOutline,
    angle: f64,
    tilt: f64,
    outer_stroke: &Stroke,
    inner_stroke: &Stroke,
    outer: Color,
    inner: Color,
) {
    let amount = tilt_shading_amount(tilt, outline.tilt_shading);
    let axes = tilt_shading_axes(amount);
    let rx = (r * outline.roundness * axes.x).max(2.0);
    let ry = (r * axes.y).max(2.0);
    if (rx - ry).abs() < 0.35 {
        let ring = Circle::new(center, rx);
        painter.stroke(ring, outer_stroke, outer).draw();
        painter.stroke(ring, inner_stroke, inner).draw();
    } else {
        let ellipse = Ellipse::new(center, Vec2::new(rx, ry), angle);
        painter.stroke(ellipse, outer_stroke, outer).draw();
        painter.stroke(ellipse, inner_stroke, inner).draw();
    }
}

/// Organic multi-tuft hog-bristle contour built from the stamp engine's 9 bristle offsets.
fn wedge_outline(r: f64, roundness: f64) -> BezPath {
    let half_along = (r * WEDGE_ALONG_RATIO * roundness).max(2.0);
    let hard_y = r * WEDGE_HARD_OFFSET;
    let soft_y = -r * 0.92;
    let mut path = BezPath::new();
    path.move_to((-half_along, hard_y));
    path.line_to((half_along, hard_y));
    path.curve_to(
        (half_along * 0.9, soft_y),
        (-half_along * 0.9, soft_y),
        (-half_along, hard_y),
    );
    path.close_path();
    path
}

fn bristle_silhouette(r: f64, roundness: f64) -> BezPath {
    let half_len = (r * 0.68 * roundness).max(2.2);
    let mut path = BezPath::new();
    // Front fibrous bristle edge (+along) with subtle tuft scallops.
    for (i, &(offset, half_w, weight)) in BRISTLES.iter().enumerate() {
        let y = offset * r * 0.94;
        let reach = half_len * (0.64 + 0.38 * weight);
        let notch = half_len * (0.48 + 0.14 * weight);
        let tip = Point::new(reach, y);
        if i == 0 {
            path.move_to(Point::new(0., y - half_w * r * 0.65));
            path.quad_to(Point::new(reach * 0.85, y - half_w * r * 0.4), tip);
        } else {
            let prev_y = BRISTLES[i - 1].0 * r * 0.94;
            let mid_y = (prev_y + y) * 0.5;
            path.quad_to(Point::new(notch, mid_y), tip);
        }
    }
    let last = BRISTLES[BRISTLES.len() - 1];
    let bottom_y = last.0 * r * 0.94 + last.1 * r * 0.65;
    path.quad_to(
        Point::new(half_len * 0.7, bottom_y),
        Point::new(0., bottom_y),
    );
    // Back heel of the bristle ferrule (-along), slightly smoother.
    for (i, &(offset, _, weight)) in BRISTLES.iter().enumerate().rev() {
        let y = offset * r * 0.94;
        let reach = -half_len * (0.58 + 0.32 * weight);
        if i + 1 == BRISTLES.len() {
            path.quad_to(Point::new(reach * 0.85, bottom_y), Point::new(reach, y));
        } else {
            let next_y = BRISTLES[i + 1].0 * r * 0.94;
            let mid_y = (next_y + y) * 0.5;
            path.quad_to(Point::new(reach * 0.72, mid_y), Point::new(reach, y));
        }
    }
    path.close_path();
    path
}

/// Multi-strand spaced tines showing hair rake width and tooth separation.
fn rake_tines(r: f64, roundness: f64) -> BezPath {
    const TINES: [(f64, f64); 5] = [
        (-0.76, 0.13),
        (-0.38, 0.16),
        (0.0, 0.18),
        (0.38, 0.16),
        (0.76, 0.13),
    ];
    let mut path = BezPath::new();
    for &(offset, width) in &TINES {
        let cy = offset * r;
        let ry = (width * r).max(1.4);
        let rx = (ry * (0.85 + 0.65 * roundness)).max(1.4);
        let e = Ellipse::new(Point::new(0., cy), Vec2::new(rx, ry), 0.);
        for el in e.path_elements(0.25) {
            path.push(el);
        }
    }
    path
}

/// Sculpted pointed-oval outline for tapered hair locks and silk highlights.
fn almond_outline(r: f64, aspect: f64) -> BezPath {
    let half_w = (r * 0.94).max(3.0);
    let half_h = (r * aspect).max(2.0);
    let mut path = BezPath::new();
    path.move_to(Point::new(0., -half_w));
    path.curve_to(
        Point::new(half_h * 1.25, -half_w * 0.45),
        Point::new(half_h * 1.25, half_w * 0.45),
        Point::new(0., half_w),
    );
    path.curve_to(
        Point::new(-half_h * 1.25, half_w * 0.45),
        Point::new(-half_h * 1.25, -half_w * 0.45),
        Point::new(0., -half_w),
    );
    path.close_path();
    path
}

/// Organic faceted chalk/charcoal contour for `Tip::Pastel`.
fn pastel_outline(r: f64, roundness: f64) -> BezPath {
    let n = PASTEL_FACETS.len();
    let mut path = BezPath::new();
    for (i, &scale) in PASTEL_FACETS.iter().enumerate() {
        let theta = i as f64 / n as f64 * TAU;
        let (sin, cos) = theta.sin_cos();
        let pt = Point::new(cos * r * scale * roundness, sin * r * scale);
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    path.close_path();
    path
}

const fn outline_stroke(inner_width: f64) -> f64 {
    inner_width + OUTER_STROKE - 0.6
}
