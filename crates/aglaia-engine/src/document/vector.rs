//! Resolution-independent variable-width line art. Display, hit testing, and
//! scanline export share the same exact tapered capsule geometry.
use std::{f64::consts::PI, sync::Arc};

use xilem::kurbo::{BezPath, Circle, Point, Rect, Shape, Vec2};

use crate::{brush::over, config::TOOL_DIAMETER};

use super::WORLD_LIMIT;

pub const MAX_POINTS: usize = 1_048_576;
pub const MAX_PATH_POINTS: usize = 16_384;
pub const MAX_PATHS: usize = 16_384;
const MIN_WIDTH: f64 = 0.5;
const MIN_PIECE_LEN: f64 = 1.0;
const CIRCLE_TOLERANCE: f64 = 0.1;

#[derive(Clone, Debug)]
pub struct InkPath {
    pub points: Vec<Point>,
    pub width: u32,
    /// Optional per-point diameters matching `points.len()`. `None` represents
    /// a constant-width path using `width`.
    pub widths: Option<Vec<f32>>,
    pub color: [u8; 4],
    pub bounds: Rect,
}

impl InkPath {
    pub fn new(points: Vec<Point>, width: u32, color: [u8; 4]) -> Result<Self, &'static str> {
        if !TOOL_DIAMETER.contains(&width) {
            return Err("Invalid path size");
        }
        Self::build(points, None, width, color)
    }

    pub fn with_widths(
        points: Vec<Point>,
        widths: Vec<f32>,
        color: [u8; 4],
    ) -> Result<Self, &'static str> {
        if points.len() != widths.len() || points.is_empty() {
            return Err("Invalid path widths");
        }
        let max_limit = f64::from(*TOOL_DIAMETER.end());
        let mut max_w = 0.0_f64;
        for &w in &widths {
            let wf = f64::from(w);
            if !wf.is_finite() || wf <= 0. || wf > max_limit {
                return Err("Invalid path size");
            }
            max_w = max_w.max(wf);
        }
        let width = (max_w.round() as u32).clamp(*TOOL_DIAMETER.start(), *TOOL_DIAMETER.end());
        Self::build(points, Some(widths), width, color)
    }

    fn build(
        points: Vec<Point>,
        widths: Option<Vec<f32>>,
        width: u32,
        color: [u8; 4],
    ) -> Result<Self, &'static str> {
        if points.is_empty() || points.len() > MAX_PATH_POINTS {
            return Err("Invalid path size");
        }
        let mut bounds = Rect::from_points(points[0], points[0]);
        for &p in &points {
            if !p.is_finite() || p.x.abs().max(p.y.abs()) > WORLD_LIMIT as f64 {
                return Err("Path outside drawing area");
            }
            bounds = bounds.union_pt(p);
        }
        let max_r = widths.as_deref().map_or(f64::from(width) * 0.5, |ws| {
            ws.iter().copied().fold(0.0_f32, f32::max) as f64 * 0.5
        });
        let margin = max_r + 0.5;
        Ok(Self {
            points,
            width,
            widths,
            color,
            bounds: bounds.inflate(margin, margin),
        })
    }

    pub fn radius_at(&self, index: usize) -> f64 {
        self.widths
            .as_deref()
            .and_then(|ws| ws.get(index))
            .map_or(f64::from(self.width) * 0.5, |&w| f64::from(w) * 0.5)
    }

    pub fn moved(&self, by: Vec2) -> Result<Self, &'static str> {
        let points = self.points.iter().map(|p| *p + by).collect();
        match &self.widths {
            Some(widths) => Self::with_widths(points, widths.clone(), self.color),
            None => Self::new(points, self.width, self.color),
        }
    }

    /// Return a smoothed copy with endpoints pinned using weighted neighbor averaging.
    pub fn smoothed(&self) -> Result<Self, &'static str> {
        let n = self.points.len();
        if n < 3 {
            return Ok(self.clone());
        }
        let mut next_pts = self.points.clone();
        let mut next_w = self.widths.clone();
        for i in 1..n - 1 {
            let prev = self.points[i - 1].to_vec2();
            let curr = self.points[i].to_vec2();
            let next = self.points[i + 1].to_vec2();
            let avg = prev * 0.25 + curr * 0.5 + next * 0.25;
            next_pts[i] = Point::new(avg.x, avg.y);
            if let (Some(src), Some(dst)) = (&self.widths, &mut next_w) {
                dst[i] = src[i - 1] * 0.25 + src[i] * 0.5 + src[i + 1] * 0.25;
            }
        }
        match next_w {
            Some(widths) => Self::with_widths(next_pts, widths, self.color),
            None => Self::new(next_pts, self.width, self.color),
        }
    }

    /// Scale the path thickness uniformly (preserving taper proportions).
    /// Constant-width paths always step by at least 1 px in the requested direction.
    pub fn scaled_width(&self, factor: f64) -> Result<Self, &'static str> {
        let min_d = *TOOL_DIAMETER.start();
        let max_d = *TOOL_DIAMETER.end();
        let max_w = f64::from(max_d);
        match &self.widths {
            Some(widths) => {
                let scaled = widths
                    .iter()
                    .map(|&w| (f64::from(w) * factor).clamp(MIN_WIDTH, max_w) as f32)
                    .collect();
                Self::with_widths(self.points.clone(), scaled, self.color)
            }
            None => {
                let raw = (f64::from(self.width) * factor).round() as u32;
                let next = if factor > 1. {
                    raw.max(self.width.saturating_add(1))
                } else if factor < 1. {
                    raw.min(self.width.saturating_sub(1))
                } else {
                    self.width
                }
                .clamp(min_d, max_d);
                Self::new(self.points.clone(), next, self.color)
            }
        }
    }

    /// Restyle color and peak diameter while preserving variable taper proportions.
    pub fn restyled(&self, target_diameter: u32, color: [u8; 4]) -> Result<Self, &'static str> {
        let max_w = f64::from(*TOOL_DIAMETER.end());
        match &self.widths {
            Some(widths) => {
                let cur_max = widths
                    .iter()
                    .copied()
                    .fold(0.0_f32, f32::max)
                    .max(MIN_WIDTH as f32) as f64;
                let scale = f64::from(target_diameter) / cur_max;
                let scaled = widths
                    .iter()
                    .map(|&w| (f64::from(w) * scale).clamp(MIN_WIDTH, max_w) as f32)
                    .collect();
                Self::with_widths(self.points.clone(), scaled, color)
            }
            None => Self::new(self.points.clone(), target_diameter, color),
        }
    }

    /// Smoothly bend the path near `grab` by `delta` using a cosine falloff.
    pub fn pinched(&self, grab: Point, delta: Vec2, radius: f64) -> Result<Self, &'static str> {
        if radius <= 1e-4 {
            return Ok(self.clone());
        }
        let points = self
            .points
            .iter()
            .map(|&p| {
                let d = p.distance(grab);
                if d >= radius {
                    p
                } else {
                    let w = 0.5 * (1. + (PI * d / radius).cos());
                    p + delta * w
                }
            })
            .collect();
        match &self.widths {
            Some(widths) => Self::with_widths(points, widths.clone(), self.color),
            None => Self::new(points, self.width, self.color),
        }
    }

    /// Locally thicken or taper widths around `center` within `radius`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn adjusted_width_near(
        &self,
        center: Point,
        radius: f64,
        factor: f64,
    ) -> Result<Self, &'static str> {
        if radius <= 1e-4 {
            return Ok(self.clone());
        }
        let max_w = f64::from(*TOOL_DIAMETER.end());
        let base = self.width as f32;
        let widths = self
            .points
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let cur = self
                    .widths
                    .as_deref()
                    .and_then(|ws| ws.get(i).copied())
                    .unwrap_or(base);
                let d = p.distance(center);
                if d >= radius {
                    cur
                } else {
                    let w = 0.5 * (1. + (PI * d / radius).cos());
                    let scale = 1. + (factor - 1.) * w;
                    (f64::from(cur) * scale).clamp(MIN_WIDTH, max_w) as f32
                }
            })
            .collect();
        Self::with_widths(self.points.clone(), widths, self.color)
    }

    /// Trim the overshoot span containing `hit` between the nearest crossings
    /// with `siblings` (or self-intersections), preserving interpolated widths.
    /// Returns 0 pieces to delete the path, 1 to trim an end, or 2 to split.
    pub fn erase_segment_between_crossings(
        &self,
        hit: Point,
        self_index: usize,
        siblings: &[Arc<InkPath>],
    ) -> Result<Vec<Self>, &'static str> {
        let n = self.points.len();
        if n < 2 {
            return Ok(Vec::new());
        }
        let cum = arc_lengths(&self.points);
        let total = *cum.last().unwrap_or(&0.);
        if total <= MIN_PIECE_LEN {
            return Ok(Vec::new());
        }
        let s_hit = closest_arc_length(&self.points, &cum, hit);
        let mut cuts = Vec::<f64>::new();
        for (i, (a, b)) in self
            .points
            .windows(2)
            .enumerate()
            .map(|(i, w)| (i, (w[0], w[1])))
        {
            let seg_len = cum[i + 1] - cum[i];
            if seg_len <= 1e-6 {
                continue;
            }
            for (other_idx, other) in siblings.iter().enumerate() {
                if other.points.len() < 2 {
                    continue;
                }
                if other_idx != self_index && self.bounds.intersect(other.bounds).area() == 0. {
                    continue;
                }
                for (j, ow) in other.points.windows(2).enumerate() {
                    if other_idx == self_index && i.abs_diff(j) <= 1 {
                        continue;
                    }
                    if let Some(t) = segment_intersection(a, b, ow[0], ow[1]) {
                        let s = cum[i] + t * seg_len;
                        if s > 1e-3 && s < total - 1e-3 {
                            cuts.push(s);
                        }
                    }
                }
            }
        }
        if cuts.is_empty() {
            return Ok(Vec::new());
        }
        cuts.sort_by(f64::total_cmp);
        let mut stops = Vec::with_capacity(cuts.len() + 2);
        stops.push(0.0);
        for s in cuts {
            if s - *stops.last().expect("has 0") > 1e-3 && total - s > 1e-3 {
                stops.push(s);
            }
        }
        stops.push(total);
        if stops.len() <= 2 {
            return Ok(Vec::new());
        }
        // Pick the unique interval `[stops[idx], stops[idx + 1]]` containing `s_hit`
        // so clicking dead-center on a crossing trims only one side, never both.
        let idx = stops
            .partition_point(|&v| v < s_hit)
            .saturating_sub(1)
            .min(stops.len() - 2);
        let lo = stops[idx];
        let hi = stops[idx + 1];
        let mut out = Vec::with_capacity(2);
        if lo >= MIN_PIECE_LEN {
            out.push(self.slice(0., lo, &cum)?);
        }
        if total - hi >= MIN_PIECE_LEN {
            out.push(self.slice(hi, total, &cum)?);
        }
        Ok(out)
    }

    fn slice(&self, s0: f64, s1: f64, cum: &[f64]) -> Result<Self, &'static str> {
        let mut pts = Vec::new();
        let mut ws = self.widths.is_some().then(Vec::new);
        let sample_at = |s: f64| -> (Point, f32) {
            let idx = cum
                .partition_point(|&v| v < s)
                .saturating_sub(1)
                .min(self.points.len().saturating_sub(2));
            let len = (cum[idx + 1] - cum[idx]).max(1e-9);
            let t = ((s - cum[idx]) / len).clamp(0., 1.);
            let p = self.points[idx].lerp(self.points[idx + 1], t);
            let r0 = self.radius_at(idx) * 2.;
            let r1 = self.radius_at(idx + 1) * 2.;
            (p, (r0 + (r1 - r0) * t) as f32)
        };
        let (p0, w0) = sample_at(s0);
        pts.push(p0);
        if let Some(ws) = &mut ws {
            ws.push(w0);
        }
        for (i, &s) in cum.iter().enumerate() {
            if s > s0 + 1e-4 && s < s1 - 1e-4 {
                pts.push(self.points[i]);
                if let (Some(dst), Some(src)) = (&mut ws, &self.widths) {
                    dst.push(src[i]);
                }
            }
        }
        let (p1, w1) = sample_at(s1);
        if pts.last().is_none_or(|last| last.distance(p1) > 1e-4) {
            pts.push(p1);
            if let Some(ws) = &mut ws {
                ws.push(w1);
            }
        }
        match ws {
            Some(widths) => Self::with_widths(pts, widths, self.color),
            None => Self::new(pts, self.width, self.color),
        }
    }

    fn segments(&self) -> impl Iterator<Item = (usize, Point, usize, Point)> + '_ {
        let len = self.points.len();
        (0..len.max(1)).map(move |i| {
            let j = (i + 1).min(len - 1);
            (i, self.points[i], j, self.points[j])
        })
    }

    pub fn hit(&self, p: Point, tolerance: f64) -> bool {
        if !self.bounds.inflate(tolerance, tolerance).contains(p) {
            return false;
        }
        self.segments().any(|(i, a, j, b)| {
            let t = segment_t(p, a, b);
            let r = lerp(self.radius_at(i), self.radius_at(j), t);
            p.distance(a + (b - a) * t) <= r + tolerance
        })
    }

    /// Max coverage within a path prevents dark seams between segments.
    fn accumulate(&self, x0: i32, y: i32, out: &mut [[u8; 4]], mask: &mut [u8]) {
        let y = y as f64 + 0.5;
        if y < self.bounds.y0 || y > self.bounds.y1 {
            return;
        }
        let mut touched = out.len()..0;
        for (i, a, j, b) in self.segments() {
            let ra = self.radius_at(i) + 0.5;
            let rb = self.radius_at(j) + 0.5;
            let r_max = ra.max(rb);
            if y < a.y.min(b.y) - r_max || y > a.y.max(b.y) + r_max {
                continue;
            }
            let left = ((a.x.min(b.x) - r_max - x0 as f64).floor() as usize).min(out.len());
            let right = ((a.x.max(b.x) + r_max - x0 as f64).ceil() as usize).min(out.len());
            if right <= left {
                continue;
            }
            touched.start = touched.start.min(left);
            touched.end = touched.end.max(right);
            for (k, c) in mask[left..right].iter_mut().enumerate() {
                let p = Point::new(x0 as f64 + (left + k) as f64 + 0.5, y);
                let t = segment_t(p, a, b);
                let radius = lerp(ra, rb, t);
                let coverage = (radius - p.distance(a + (b - a) * t)).clamp(0., 1.);
                *c = (*c).max((coverage * self.color[3] as f64).round() as u8);
            }
        }
        for i in touched {
            if mask[i] == 0 {
                continue;
            }
            let mut src = self.color;
            src[3] = std::mem::take(&mut mask[i]);
            out[i] = over(src, out[i]);
        }
    }
}

/// Build the exact GPU geometry for a stroke:
/// - Variable-width (`widths: Some`): a `Fill::NonZero` union of exact outer-tangent
///   trapezoids and matching-winding round joint circles. Zero hairpin bow-ties and
///   exact parity with `InkPath::hit` and scanline export.
/// - Constant-width (`widths: None`): the exact centerline polyline to stroke with
///   round caps and joins.
pub fn ink_outline(points: &[Point], widths: Option<&[f32]>, width: u32) -> BezPath {
    let mut path = BezPath::new();
    let Some((&first, rest)) = points.split_first() else {
        return path;
    };
    let Some(widths) = widths else {
        path.move_to(first);
        for &p in rest {
            path.line_to(p);
        }
        return path;
    };
    let r0 = f64::from(widths.first().copied().unwrap_or(width as f32)) * 0.5;
    path.extend(Circle::new(first, r0).path_elements(CIRCLE_TOLERANCE));
    for i in 0..rest.len() {
        let a = points[i];
        let b = points[i + 1];
        let ra = f64::from(widths[i]) * 0.5;
        let rb = f64::from(widths[i + 1]) * 0.5;
        let d = b - a;
        let len = d.hypot();
        if len > (ra - rb).abs() + 1e-6 {
            let u = d / len;
            let n = Vec2::new(-u.y, u.x);
            let cos_phi = ((ra - rb) / len).clamp(-1., 1.);
            let sin_phi = (1. - cos_phi * cos_phi).max(0.).sqrt();
            let t1 = u * cos_phi + n * sin_phi;
            let t2 = u * cos_phi - n * sin_phi;
            // Clockwise in Y-down (positive signed area), matching `Circle::path_elements`
            // so `Fill::NonZero` computes a clean union with no holes or double-alpha seams.
            path.move_to(a + t2 * ra);
            path.line_to(b + t2 * rb);
            path.line_to(b + t1 * rb);
            path.line_to(a + t1 * ra);
            path.close_path();
        }
        path.extend(Circle::new(b, rb).path_elements(CIRCLE_TOLERANCE));
    }
    path
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn segment_t(p: Point, a: Point, b: Point) -> f64 {
    let delta = b - a;
    ((p - a).dot(delta) / delta.hypot2().max(f64::EPSILON)).clamp(0., 1.)
}

fn arc_lengths(points: &[Point]) -> Vec<f64> {
    let mut cum = Vec::with_capacity(points.len());
    cum.push(0.);
    for w in points.windows(2) {
        let prev = *cum.last().unwrap_or(&0.);
        cum.push(prev + w[0].distance(w[1]));
    }
    cum
}

fn closest_arc_length(points: &[Point], cum: &[f64], hit: Point) -> f64 {
    let mut best_d = f64::INFINITY;
    let mut best_s = 0.;
    for (i, w) in points.windows(2).enumerate() {
        let t = segment_t(hit, w[0], w[1]);
        let d = hit.distance(w[0].lerp(w[1], t));
        if d < best_d {
            best_d = d;
            best_s = cum[i] + t * (cum[i + 1] - cum[i]);
        }
    }
    best_s
}

/// Proper segment intersection returning parameter `t ∈ [0, 1]` along `(a0, a1)`.
fn segment_intersection(a0: Point, a1: Point, b0: Point, b1: Point) -> Option<f64> {
    let r = a1 - a0;
    let s = b1 - b0;
    let denom = r.cross(s);
    if denom.abs() < 1e-9 {
        return None;
    }
    let qp = b0 - a0;
    let t = qp.cross(s) / denom;
    let u = qp.cross(r) / denom;
    ((0. ..=1.).contains(&t) && (0. ..=1.).contains(&u)).then_some(t)
}

pub fn vector_row(paths: &[Arc<InkPath>], x: i32, y: i32, out: &mut [[u8; 4]], mask: &mut [u8]) {
    out.fill([0; 4]);
    for path in paths {
        path.accumulate(x, y, out, mask)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_width_hit_and_scanline_match_taper() {
        let p = InkPath::with_widths(
            vec![Point::new(0., 20.), Point::new(40., 20.)],
            vec![2., 20.],
            [0, 0, 0, 255],
        )
        .unwrap();
        assert!(!p.hit(Point::new(2., 24.), 0.));
        assert!(p.hit(Point::new(38., 28.), 0.));
        let mut row = vec![[0; 4]; 44];
        let mut mask = vec![0; 44];
        vector_row(&[Arc::new(p)], 0, 27, &mut row, &mut mask);
        assert_eq!(row[2][3], 0);
        assert!(row[38][3] > 200);
    }

    #[test]
    fn ink_outline_quads_and_circles_share_winding_for_nonzero_union() {
        let circle_area = Circle::new(Point::ORIGIN, 10.)
            .to_path(CIRCLE_TOLERANCE)
            .area();
        let outline = ink_outline(
            &[
                Point::new(0., 0.),
                Point::new(40., 0.),
                Point::new(0., 4.), // sharp 180-degree hairpin bend
            ],
            Some(&[4., 16., 2.]),
            16,
        );
        // Every subpath (circles and tangent trapezoids) must have the same area sign
        // so `Fill::NonZero` never cancels out overlapping geometry.
        assert!(outline.area().signum() == circle_area.signum());
        assert!(outline.area().abs() > circle_area.abs());
    }

    #[test]
    fn intersection_eraser_trims_overshoot_splits_middle_and_handles_exact_crossing() {
        let horiz = Arc::new(
            InkPath::with_widths(
                vec![Point::new(0., 20.), Point::new(100., 20.)],
                vec![2., 10.],
                [0, 0, 0, 255],
            )
            .unwrap(),
        );
        let vert_l = Arc::new(
            InkPath::new(
                vec![Point::new(30., 0.), Point::new(30., 40.)],
                4,
                [0, 0, 0, 255],
            )
            .unwrap(),
        );
        let vert_r = Arc::new(
            InkPath::new(
                vec![Point::new(70., 0.), Point::new(70., 40.)],
                4,
                [0, 0, 0, 255],
            )
            .unwrap(),
        );
        let all = [horiz.clone(), vert_l, vert_r];
        let trimmed = horiz
            .erase_segment_between_crossings(Point::new(10., 20.), 0, &all)
            .unwrap();
        assert_eq!(trimmed.len(), 1);
        assert!((trimmed[0].points[0].x - 30.).abs() < 1e-6);
        assert!((trimmed[0].points[1].x - 100.).abs() < 1e-6);
        assert!(trimmed[0].widths.as_ref().unwrap()[0] > 4.0);

        let split = horiz
            .erase_segment_between_crossings(Point::new(50., 20.), 0, &all)
            .unwrap();
        assert_eq!(split.len(), 2);
        assert!((split[0].points.last().unwrap().x - 30.).abs() < 1e-6);
        assert!((split[1].points[0].x - 70.).abs() < 1e-6);

        // Clicking dead-center on a crossing trims only one side, never wiping both.
        let on_cross = horiz
            .erase_segment_between_crossings(Point::new(30., 20.), 0, &all)
            .unwrap();
        assert_eq!(on_cross.len(), 1);
        assert!((on_cross[0].points[0].x - 30.).abs() < 1e-6);

        // Sub-pixel micro-stubs are discarded instead of left behind as specks.
        let near_end = Arc::new(
            InkPath::new(
                vec![Point::new(0.4, 0.), Point::new(0.4, 40.)],
                4,
                [0, 0, 0, 255],
            )
            .unwrap(),
        );
        let stub_test = horiz
            .erase_segment_between_crossings(Point::new(50., 20.), 0, &[horiz.clone(), near_end])
            .unwrap();
        assert!(stub_test.is_empty());
    }

    #[test]
    fn thin_constant_width_paths_scale_by_at_least_one_pixel() {
        let one = InkPath::new(vec![Point::new(0., 0.), Point::new(10., 0.)], 1, [0; 4]).unwrap();
        assert_eq!(one.scaled_width(1.2).unwrap().width, 2);
        let two = InkPath::new(vec![Point::new(0., 0.), Point::new(10., 0.)], 2, [0; 4]).unwrap();
        assert_eq!(two.scaled_width(1.2).unwrap().width, 3);
        assert_eq!(two.scaled_width(1. / 1.2).unwrap().width, 1);
    }

    #[test]
    fn smooth_pinch_restyle_and_width_edit_preserve_endpoints_and_bounds() {
        let p = InkPath::with_widths(
            vec![
                Point::new(0., 0.),
                Point::new(10., 12.),
                Point::new(20., 0.),
            ],
            vec![4., 8., 4.],
            [0, 0, 0, 255],
        )
        .unwrap();
        let s = p.smoothed().unwrap();
        assert_eq!(s.points[0], p.points[0]);
        assert_eq!(s.points[2], p.points[2]);
        assert!(s.points[1].y < 12.);
        let bent = p
            .pinched(Point::new(10., 12.), Vec2::new(0., -6.), 8.)
            .unwrap();
        assert!((bent.points[1].y - 6.).abs() < 1e-6);
        let restyled = p.restyled(16, [255, 0, 0, 255]).unwrap();
        assert_eq!(restyled.color, [255, 0, 0, 255]);
        assert_eq!(restyled.widths.as_deref(), Some(&[8.0, 16.0, 8.0][..]));
        let thick = p.adjusted_width_near(Point::new(10., 12.), 8., 2.).unwrap();
        assert!((thick.widths.unwrap()[1] - 16.).abs() < 1e-3);
    }
}
