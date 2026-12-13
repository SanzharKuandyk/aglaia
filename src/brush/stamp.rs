//! Coverage and spacing are independent of the document and undo system.
use super::{Brush, Quality, Sample, Tip};
use xilem::kurbo::{Rect, Vec2};

/// Paper stays fixed under the tip. A fine tooth sits over a coarser fiber pattern.
fn paper(x: i32, y: i32) -> f64 {
    fn noise(x: i32, y: i32) -> f64 {
        let seed = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663);
        let value = (seed ^ (seed >> 11)).wrapping_mul(2654435761);
        f64::from(value >> 24) / 255.
    }
    0.64 * noise(x, y) + 0.26 * noise(x >> 1, y >> 1) + 0.10 * noise((x + y) >> 2, y >> 1)
}

struct Stamp {
    brush: Brush,
    radius: f64,
    pressure: f64,
    normal: Vec2,
}
impl Stamp {
    fn coverage(&self, dx: f64, dy: f64, x: i32, y: i32) -> u8 {
        let r = self.radius;
        let b = self.brush;
        let d2 = dx * dx + dy * dy;
        if d2 > (r + 0.5) * (r + 0.5) {
            return 0;
        }
        let d = d2.sqrt();
        let softness = 1. - b.hardness as f64 / 100.;
        let mut k = match b.tip {
            Tip::Air => {
                let falloff = (1. - d2 / (r * r)).max(0.);
                falloff * (1. - softness + softness * falloff)
            }
            Tip::Flat => {
                let major = (dx + dy).abs() * std::f64::consts::FRAC_1_SQRT_2;
                let minor = (dy - dx).abs() * std::f64::consts::FRAC_1_SQRT_2;
                ((r * 0.86 - major).min(r * 0.31 - minor) + 0.5) / (1. + r * 0.33 * softness)
            }
            Tip::Rake => {
                let cross = self.normal.x * dx + self.normal.y * dy;
                let width = (r * 0.065).max(0.43);
                let mut distance = f64::INFINITY;
                for offset in [-0.84, -0.56, -0.36, -0.13, 0.17, 0.32, 0.65, 0.86] {
                    distance = distance.min((cross - offset * r).abs())
                }
                let filament = (width + 0.5 - distance) / (1. + softness * width);
                filament.min((r + 0.5 - d) / (1. + r * 0.3))
            }
            _ => (r + 0.5 - d) / (1. + r * softness),
        }
        .clamp(0., 1.);
        if b.grain > 0 && k > 0. {
            let tooth = paper(x, y);
            let texture = if b.tip == Tip::Pencil {
                let contact = (0.62 + 0.78 * self.pressure - tooth * 1.35).clamp(0., 1.);
                contact * (0.32 + 0.68 * self.pressure)
            } else {
                1. - tooth
            };
            k *= 1. - (1. - texture) * b.grain as f64 / 100.;
        }
        if matches!(b.tip, Tip::Air | Tip::Wash) {
            k *= 0.3 + 0.7 * self.pressure
        }
        (k * b.opacity as f64 * 2.55).round() as u8
    }

    fn rows(
        &self,
        point: xilem::kurbo::Point,
        bounds: Rect,
        emit: &mut impl FnMut(i32, i32, &[u8]),
    ) {
        let outer = self.radius + 0.5;
        let left = ((point.x - outer).floor() as i32).max(bounds.x0 as i32);
        let right = ((point.x + outer).ceil() as i32).min(bounds.x1 as i32);
        if left >= right {
            return;
        }
        let top = ((point.y - outer).floor() as i32).max(bounds.y0 as i32);
        let bottom = ((point.y + outer).ceil() as i32).min(bounds.y1 as i32);
        let mut row = [0; 132];
        let values = &mut row[..(right - left) as usize];
        for y in top..bottom {
            for (j, value) in values.iter_mut().enumerate() {
                let x = left + j as i32;
                *value = self.coverage(x as f64 + 0.5 - point.x, y as f64 + 0.5 - point.y, x, y);
            }
            emit(y, left, values);
        }
    }
}

impl Brush {
    fn radius(self, pressure: f64) -> f64 {
        let pressure = pressure.clamp(0., 1.);
        let curve = if self.tip == Tip::Nib {
            pressure * pressure.sqrt()
        } else {
            pressure
        };
        (self.diameter.min(128) as f64 * 0.5 * (1. - self.sensitivity as f64 / 100. * (1. - curve)))
            .max(0.4)
    }

    pub fn spans(
        self,
        from: Sample,
        to: Sample,
        bounds: Rect,
        mut emit: impl FnMut(i32, i32, &[u8]),
    ) {
        let delta = to.position - from.position;
        let distance = delta.hypot();
        let normal = if distance > 0. {
            Vec2::new(-delta.y, delta.x) / distance
        } else {
            Vec2::new(0., 1.)
        };
        let spacing = match self.quality {
            Quality::Fast => 0.62,
            Quality::Balanced => 0.32,
            Quality::Fine => 0.14,
        };
        let interval = (self.radius(from.pressure.min(to.pressure)) * spacing).max(0.5);
        let steps = (distance / interval).ceil() as usize;
        for i in 0..=steps {
            let t = if steps == 0 {
                1.
            } else {
                i as f64 / steps as f64
            };
            let pressure = (from.pressure + (to.pressure - from.pressure) * t).clamp(0., 1.);
            let stamp = Stamp {
                brush: self,
                radius: self.radius(pressure),
                pressure,
                normal,
            };
            stamp.rows(from.position.lerp(to.position, t), bounds, &mut emit)
        }
    }
}
