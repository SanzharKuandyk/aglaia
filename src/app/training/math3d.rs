//! Lightweight 3D projection, lighting and vector construction primitives
//! shared across procedural training drills.
//!
//! Coordinate convention: right-handed (+X right, +Y up, +Z toward viewer).
//! Camera sits at `(0, 0, distance)` looking toward the origin along `-Z`.

use std::ops::{Add, Mul, Neg, Sub};

use xilem::{
    Color,
    kurbo::{BezPath, Cap, Circle, Join, Line, Point, Rect, Stroke},
    masonry::imaging::{PaintSink, Painter},
};

const NEAR_PLANE: f64 = 0.15;
const MAX_VP_DIAGONAL_MULT: f64 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub(crate) const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub(crate) const X: Self = Self {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    pub(crate) const Y: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    pub(crate) const Z: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    pub(crate) const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub(crate) fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub(crate) fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub(crate) fn len_sq(self) -> f64 {
        self.dot(self)
    }

    pub(crate) fn len(self) -> f64 {
        self.len_sq().sqrt()
    }

    pub(crate) fn normalized(self) -> Self {
        let l = self.len();
        if l > 1e-9 { self * (1.0 / l) } else { Self::Y }
    }

    pub(crate) fn lerp(self, other: Self, t: f64) -> Self {
        self + (other - self) * t
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Self;

    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// 3x3 rotation matrix stored as three basis columns `(cx, cy, cz)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mat3 {
    pub cx: Vec3,
    pub cy: Vec3,
    pub cz: Vec3,
}

impl Mat3 {
    pub(crate) fn from_cols(cx: Vec3, cy: Vec3, cz: Vec3) -> Self {
        Self { cx, cy, cz }
    }

    pub(crate) fn rot_x(a: f64) -> Self {
        let (s, c) = a.sin_cos();
        Self::from_cols(Vec3::X, Vec3::new(0.0, c, s), Vec3::new(0.0, -s, c))
    }

    pub(crate) fn rot_y(a: f64) -> Self {
        let (s, c) = a.sin_cos();
        Self::from_cols(Vec3::new(c, 0.0, -s), Vec3::Y, Vec3::new(s, 0.0, c))
    }

    pub(crate) fn rot_z(a: f64) -> Self {
        let (s, c) = a.sin_cos();
        Self::from_cols(Vec3::new(c, s, 0.0), Vec3::new(-s, c, 0.0), Vec3::Z)
    }

    /// Apply roll (Z), then pitch (X), then yaw (Y).
    pub(crate) fn from_euler(yaw: f64, pitch: f64, roll: f64) -> Self {
        Self::rot_y(yaw)
            .mul_mat(Self::rot_x(pitch))
            .mul_mat(Self::rot_z(roll))
    }

    pub(crate) fn from_axis_angle(axis: Vec3, angle: f64) -> Self {
        let u = axis.normalized();
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        Self::from_cols(
            Vec3::new(
                t * u.x * u.x + c,
                t * u.x * u.y + s * u.z,
                t * u.x * u.z - s * u.y,
            ),
            Vec3::new(
                t * u.x * u.y - s * u.z,
                t * u.y * u.y + c,
                t * u.y * u.z + s * u.x,
            ),
            Vec3::new(
                t * u.x * u.z + s * u.y,
                t * u.y * u.z - s * u.x,
                t * u.z * u.z + c,
            ),
        )
    }

    pub(crate) fn mul_vec(self, v: Vec3) -> Vec3 {
        self.cx * v.x + self.cy * v.y + self.cz * v.z
    }

    pub(crate) fn mul_mat(self, rhs: Self) -> Self {
        Self::from_cols(
            self.mul_vec(rhs.cx),
            self.mul_vec(rhs.cy),
            self.mul_vec(rhs.cz),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Camera {
    pub distance: f64,
    /// Vertical field-of-view in radians. Values `<= 0.02` fall back to orthographic.
    pub fov_rad: f64,
    /// Pitch of camera relative to world horizon (radians, positive = looking down).
    pub pitch: f64,
    /// Optional roll of camera around view axis.
    pub roll: f64,
}

impl Camera {
    pub(crate) fn new(distance: f64, fov_rad: f64) -> Self {
        Self {
            distance,
            fov_rad,
            pitch: 0.0,
            roll: 0.0,
        }
    }

    pub(crate) fn with_pitch(mut self, pitch: f64) -> Self {
        self.pitch = pitch;
        self
    }

    pub(crate) fn focal_length(&self, rect: Rect) -> f64 {
        let half = rect.width().min(rect.height()) * 0.5;
        if self.fov_rad <= 0.02 {
            half
        } else {
            half / (self.fov_rad * 0.5).tan()
        }
    }

    /// Transform a world point into camera space (camera at origin looking down `-Z`).
    /// Positive `pitch` elevates the camera above the horizon looking downward.
    pub(crate) fn to_camera(self, p: Vec3) -> Vec3 {
        let rot = Mat3::rot_z(-self.roll).mul_mat(Mat3::rot_x(self.pitch));
        let rotated = rot.mul_vec(p);
        Vec3::new(rotated.x, rotated.y, rotated.z - self.distance)
    }

    /// Camera eye position in world coordinates.
    pub(crate) fn eye_world(&self) -> Vec3 {
        let inv = Mat3::rot_x(-self.pitch).mul_mat(Mat3::rot_z(self.roll));
        inv.mul_vec(Vec3::new(0.0, 0.0, self.distance))
    }

    pub(crate) fn project(&self, p: Vec3, rect: Rect, unit_scale: f64) -> Option<Point> {
        let c = self.to_camera(p);
        let depth = -c.z;
        let center = rect.center();
        if self.fov_rad <= 0.02 {
            let s = rect.width().min(rect.height()) * 0.34 * unit_scale;
            return Some(Point::new(center.x + c.x * s, center.y - c.y * s));
        }
        if depth < NEAR_PLANE {
            return None;
        }
        let f = self.focal_length(rect) * unit_scale;
        let x = center.x + (c.x * f) / depth;
        let y = center.y - (c.y * f) / depth;
        (x.is_finite() && y.is_finite()).then_some(Point::new(x, y))
    }

    /// Project a world direction to its screen-space vanishing point, returning
    /// `None` if nearly parallel to the image plane or excessively distant.
    pub(crate) fn vanishing_point(&self, dir: Vec3, rect: Rect, unit_scale: f64) -> Option<Point> {
        if self.fov_rad <= 0.02 {
            return None;
        }
        let rot = Mat3::rot_z(-self.roll).mul_mat(Mat3::rot_x(self.pitch));
        let mut d = rot.mul_vec(dir.normalized());
        if d.z > 0.0 {
            d = -d;
        }
        let depth = -d.z;
        if depth < 0.04 {
            return None;
        }
        let f = self.focal_length(rect) * unit_scale;
        let center = rect.center();
        let vp = Point::new(center.x + (d.x * f) / depth, center.y - (d.y * f) / depth);
        let max_dist = rect.width().hypot(rect.height()) * MAX_VP_DIAGONAL_MULT;
        (vp.distance(center) <= max_dist && vp.x.is_finite() && vp.y.is_finite()).then_some(vp)
    }

    /// Screen-space horizon line endpoints (clipped to `rect`), if visible.
    pub(crate) fn horizon_line(&self, rect: Rect, unit_scale: f64) -> Option<(Point, Point)> {
        if self.fov_rad <= 0.02 {
            return None;
        }
        let left = self.vanishing_point(Vec3::new(-1.0, 0.0, -0.4), rect, unit_scale)?;
        let right = self.vanishing_point(Vec3::new(1.0, 0.0, -0.4), rect, unit_scale)?;
        let dir = right - left;
        if dir.hypot() < 1e-3 {
            return None;
        }
        let extend = rect.width().hypot(rect.height()) * 2.0 / dir.hypot();
        clip_line_to_rect(left - dir * extend, right + dir * extend, rect)
    }
}

/// 6 faces of a unit box with outward CCW winding.
pub(crate) const BOX_FACES: [[usize; 4]; 6] = [
    [0, 1, 2, 3], // -Z back
    [4, 7, 6, 5], // +Z front
    [0, 4, 5, 1], // -Y bottom
    [3, 2, 6, 7], // +Y top
    [0, 3, 7, 4], // -X left
    [1, 5, 6, 2], // +X right
];

pub(crate) const BOX_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 0),
    (4, 5),
    (5, 6),
    (6, 7),
    (7, 4),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// Each edge's two adjacent face indices in `BOX_FACES`.
pub(crate) const BOX_EDGE_FACES: [(usize, usize); 12] = [
    (0, 2),
    (0, 5),
    (0, 3),
    (0, 4),
    (1, 2),
    (1, 5),
    (1, 3),
    (1, 4),
    (2, 4),
    (2, 5),
    (3, 5),
    (3, 4),
];

#[derive(Clone, Copy, Debug)]
pub(crate) struct BoxGeom {
    pub corners: [Vec3; 8],
    pub rot: Mat3,
    pub center: Vec3,
}

impl BoxGeom {
    pub(crate) fn new(half: Vec3, rot: Mat3, center: Vec3) -> Self {
        let local = [
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, half.y, -half.z),
            Vec3::new(-half.x, half.y, -half.z),
            Vec3::new(-half.x, -half.y, half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(half.x, half.y, half.z),
            Vec3::new(-half.x, half.y, half.z),
        ];
        let mut corners = [Vec3::ZERO; 8];
        for (dst, src) in corners.iter_mut().zip(local) {
            *dst = center + rot.mul_vec(src);
        }
        Self {
            corners,
            rot,
            center,
        }
    }

    pub(crate) fn face_normal(&self, face_idx: usize) -> Vec3 {
        let [a, b, c, _] = BOX_FACES[face_idx];
        (self.corners[b] - self.corners[a])
            .cross(self.corners[c] - self.corners[a])
            .normalized()
    }

    pub(crate) fn face_center(&self, face_idx: usize) -> Vec3 {
        let [a, b, c, d] = BOX_FACES[face_idx];
        (self.corners[a] + self.corners[b] + self.corners[c] + self.corners[d]) * 0.25
    }

    pub(crate) fn face_visible(&self, face_idx: usize, eye: Vec3) -> bool {
        let n = self.face_normal(face_idx);
        let to_eye = (eye - self.face_center(face_idx)).normalized();
        n.dot(to_eye) > 0.0
    }
}

/// Build orthonormal Bishop (parallel-transport) frames `(tangent, normal, binormal)`
/// along a 3D polyline without Frenet flips at inflection points.
pub(crate) fn parallel_transport_frames(points: &[Vec3]) -> Vec<(Vec3, Vec3, Vec3)> {
    let n = points.len();
    if n < 2 {
        return vec![(Vec3::Y, Vec3::X, Vec3::Z); n];
    }
    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let t = if i == 0 {
            points[1] - points[0]
        } else if i + 1 == n {
            points[n - 1] - points[n - 2]
        } else {
            points[i + 1] - points[i - 1]
        };
        tangents.push(t.normalized());
    }
    let t0 = tangents[0];
    let seed_ref = if t0.dot(Vec3::X).abs() < 0.85 {
        Vec3::X
    } else {
        Vec3::Z
    };
    let mut normal = (seed_ref - t0 * seed_ref.dot(t0)).normalized();
    let mut binormal = t0.cross(normal).normalized();

    let mut frames = Vec::with_capacity(n);
    frames.push((t0, normal, binormal));
    for i in 1..n {
        let prev = tangents[i - 1];
        let curr = tangents[i];
        let axis = prev.cross(curr);
        let sin_a = axis.len();
        if sin_a > 1e-6 {
            let cos_a = prev.dot(curr).clamp(-1.0, 1.0);
            let angle = sin_a.atan2(cos_a);
            let rot = Mat3::from_axis_angle(axis, angle);
            normal = rot.mul_vec(normal);
        }
        // Re-orthogonalize against tangent to suppress floating drift.
        normal = (normal - curr * normal.dot(curr)).normalized();
        binormal = curr.cross(normal).normalized();
        frames.push((curr, normal, binormal));
    }
    frames
}

/// Project point `p` along `-light_dir` onto the horizontal plane `y = ground_y`.
pub(crate) fn project_to_ground(p: Vec3, light_dir: Vec3, ground_y: f64) -> Option<Vec3> {
    if light_dir.y <= 0.08 {
        return None;
    }
    let t = (p.y - ground_y) / light_dir.y;
    if t < 0.0 || !t.is_finite() {
        return None;
    }
    Some(Vec3::new(
        p.x - light_dir.x * t,
        ground_y,
        p.z - light_dir.z * t,
    ))
}

/// Andrew's monotone-chain 2D convex hull (CCW).
pub(crate) fn convex_hull_2d(points: &[Point]) -> Vec<Point> {
    let mut pts: Vec<Point> = points
        .iter()
        .copied()
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .collect();
    if pts.len() <= 2 {
        return pts;
    }
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6);
    if pts.len() <= 2 {
        return pts;
    }
    let cross =
        |o: Point, a: Point, b: Point| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut lower = Vec::with_capacity(pts.len());
    for p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper = Vec::with_capacity(pts.len());
    for p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Liang-Barsky segment clipping against an axis-aligned rectangle.
pub(crate) fn clip_line_to_rect(a: Point, b: Point, rect: Rect) -> Option<(Point, Point)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let p = [-dx, dx, -dy, dy];
    let q = [a.x - rect.x0, rect.x1 - a.x, a.y - rect.y0, rect.y1 - a.y];
    let mut u0 = 0.0_f64;
    let mut u1 = 1.0_f64;
    for i in 0..4 {
        if p[i].abs() < 1e-12 {
            if q[i] < 0.0 {
                return None;
            }
        } else {
            let t = q[i] / p[i];
            if p[i] < 0.0 {
                u0 = u0.max(t);
            } else {
                u1 = u1.min(t);
            }
        }
    }
    if u0 > u1 {
        return None;
    }
    Some((
        Point::new(a.x + u0 * dx, a.y + u0 * dy),
        Point::new(a.x + u1 * dx, a.y + u1 * dy),
    ))
}

pub(crate) fn closed_poly(pts: &[Point]) -> BezPath {
    let mut path = BezPath::new();
    if let Some((first, rest)) = pts.split_first() {
        path.move_to(*first);
        for &pt in rest {
            path.line_to(pt);
        }
        path.close_path();
    }
    path
}

pub(crate) fn open_poly(pts: &[Point]) -> BezPath {
    let mut path = BezPath::new();
    if let Some((first, rest)) = pts.split_first() {
        path.move_to(*first);
        for &pt in rest {
            path.line_to(pt);
        }
    }
    path
}

pub(crate) fn round_stroke(width: f64) -> Stroke {
    Stroke::new(width)
        .with_caps(Cap::Round)
        .with_join(Join::Round)
}

pub(crate) fn dashed_stroke(width: f64, dash: f64, gap: f64) -> Stroke {
    Stroke::new(width)
        .with_caps(Cap::Round)
        .with_dashes(0.0, [dash, gap])
}

/// Draw a clear 3D directional light arrow with a ground drop-line so elevation
/// and azimuth are unmistakable on a 2D canvas.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_light_arrow<S: PaintSink + ?Sized>(
    p: &mut Painter<'_, S>,
    cam: Camera,
    rect: Rect,
    unit_scale: f64,
    light_dir: Vec3,
    ground_y: f64,
    accent: Color,
    muted: Color,
    lw: f64,
) {
    let origin = light_dir.normalized() * 2.15 + Vec3::new(0.0, 0.25, 0.0);
    let tip = origin - light_dir.normalized() * 0.72;
    let ground_pt = Vec3::new(origin.x, ground_y, origin.z);
    let (Some(p0), Some(p1), Some(pg)) = (
        cam.project(origin, rect, unit_scale),
        cam.project(tip, rect, unit_scale),
        cam.project(ground_pt, rect, unit_scale),
    ) else {
        return;
    };
    // Ground elevation drop-line + ground shadow dot.
    p.stroke(
        Line::new(p0, pg),
        &dashed_stroke(lw * 0.75, lw * 2.5, lw * 2.0),
        muted.with_alpha(0.55),
    )
    .draw();
    p.fill(Circle::new(pg, lw * 2.0), muted.with_alpha(0.55))
        .draw();

    // Sun halo at light origin.
    p.fill(Circle::new(p0, lw * 4.2), accent.with_alpha(0.24))
        .draw();
    p.fill(Circle::new(p0, lw * 2.1), accent).draw();

    // Shaft and arrowhead.
    p.stroke(Line::new(p0, p1), &round_stroke(lw * 1.4), accent)
        .draw();
    let dir = p1 - p0;
    let len = dir.hypot().max(1e-4);
    let u = dir / len;
    let perp = xilem::kurbo::Vec2::new(-u.y, u.x);
    let head_len = lw * 5.2;
    let head_w = lw * 2.6;
    let left = p1 - u * head_len + perp * head_w;
    let right = p1 - u * head_len - perp * head_w;
    let head = open_poly(&[left, p1, right]);
    p.stroke(&head, &round_stroke(lw * 1.4), accent).draw();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_transport_frames_stay_orthonormal() {
        let mut pts = Vec::new();
        for i in 0..24 {
            let t = i as f64 / 23.0;
            pts.push(Vec3::new(
                (t * std::f64::consts::PI).sin() * 0.7,
                (t - 0.5) * 2.0,
                (t * 4.5).cos() * 0.4,
            ));
        }
        let frames = parallel_transport_frames(&pts);
        for (t, n, b) in frames {
            assert!((t.len() - 1.0).abs() < 1e-6);
            assert!((n.len() - 1.0).abs() < 1e-6);
            assert!((b.len() - 1.0).abs() < 1e-6);
            assert!(t.dot(n).abs() < 1e-6);
            assert!(t.dot(b).abs() < 1e-6);
            assert!(n.dot(b).abs() < 1e-6);
        }
    }

    #[test]
    fn convex_hull_wraps_unit_square() {
        let pts = [
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.5, 0.5),
            Point::new(1.0, 1.0),
            Point::new(0.0, 1.0),
            Point::new(0.2, 0.7),
        ];
        let hull = convex_hull_2d(&pts);
        assert_eq!(hull.len(), 4);
    }

    #[test]
    fn ground_projection_opposes_light_xz() {
        let light = Vec3::new(0.6, 0.7, 0.3).normalized();
        let hit = project_to_ground(Vec3::new(0.0, 1.0, 0.0), light, 0.0).unwrap();
        assert!(hit.x < 0.0);
        assert!(hit.z < 0.0);
        assert!(hit.y.abs() < 1e-9);
    }

    #[test]
    fn positive_camera_pitch_elevates_eye_above_horizon_looking_down() {
        let cam = Camera::new(5.4, 0.56).with_pitch(0.28);
        let eye = cam.eye_world();
        assert!(
            eye.y > 1.0,
            "positive pitch must place eye above origin: {eye:?}"
        );
        assert!(cam.to_camera(eye).len() < 1e-9);
    }
}
