//! Wet brushes sample existing pigment and mix with it before depositing new paint.
use xilem::kurbo::{Point, Vec2};

use crate::document::Layer;

const PICKUP_SAMPLE_SPREAD: f64 = 0.42;
const SMUDGE_STRENGTH_SCALE: f64 = 0.58;
pub(super) const BLENDER_PULL_RATE: f64 = 0.28;
pub(super) const WET_DILUTION_BOOST: f64 = 0.42;
pub(super) const WET_PULL_RATE: f64 = 0.44;
pub(super) const WET_RECHARGE_RATE: f64 = 0.34;

/// Sample premultiplied RGBA under the brush footprint using a 5-point cross.
pub(super) fn sample_pickup(layer: &Layer, center: Point, radius: f64) -> [f64; 4] {
    let spread = (radius * PICKUP_SAMPLE_SPREAD).max(0.5);
    let points = [
        center,
        center + Vec2::new(spread, 0.),
        center + Vec2::new(-spread, 0.),
        center + Vec2::new(0., spread),
        center + Vec2::new(0., -spread),
    ];
    let mut sum = [0.; 4];
    for p in points {
        if let Some([r, g, b, a]) = layer.pixel(p.x.floor() as i32, p.y.floor() as i32) {
            let af = f64::from(a) / 255.;
            sum[0] += f64::from(r) / 255. * af;
            sum[1] += f64::from(g) / 255. * af;
            sum[2] += f64::from(b) / 255. * af;
            sum[3] += af;
        }
    }
    sum.map(|v| v / points.len() as f64)
}

#[inline(always)]
pub(super) fn smudge_pixel(
    pickup: [f32; 4],
    dst: [u8; 4],
    strength: f32,
    alpha_locked: bool,
) -> [u8; 4] {
    let t = (strength * SMUDGE_STRENGTH_SCALE as f32).clamp(0., 1.);
    if t <= 0. {
        return dst;
    }
    const INV_255: f32 = 1. / 255.;
    let da = f32::from(dst[3]) * INV_255;
    if alpha_locked {
        if dst[3] == 0 || pickup[3] <= 1e-4 {
            return dst;
        }
        let inv_pa = pickup[3].recip();
        let blend = t * pickup[3];
        let keep = 1. - blend;
        let scale = 255. * blend * inv_pa;
        return [
            (f32::from(dst[0]) * keep + pickup[0] * scale)
                .round()
                .clamp(0., 255.) as u8,
            (f32::from(dst[1]) * keep + pickup[1] * scale)
                .round()
                .clamp(0., 255.) as u8,
            (f32::from(dst[2]) * keep + pickup[2] * scale)
                .round()
                .clamp(0., 255.) as u8,
            dst[3],
        ];
    }
    let keep = 1. - t;
    let out_a = (da * keep + pickup[3] * t).clamp(0., 1.);
    if out_a <= 1. / 510. {
        return [0; 4];
    }
    let inv_out = 255. / out_a;
    let d_scale = da * INV_255 * keep;
    [
        ((f32::from(dst[0]) * d_scale + pickup[0] * t) * inv_out)
            .round()
            .clamp(0., 255.) as u8,
        ((f32::from(dst[1]) * d_scale + pickup[1] * t) * inv_out)
            .round()
            .clamp(0., 255.) as u8,
        ((f32::from(dst[2]) * d_scale + pickup[2] * t) * inv_out)
            .round()
            .clamp(0., 255.) as u8,
        (out_a * 255.).round().clamp(0., 255.) as u8,
    ]
}
