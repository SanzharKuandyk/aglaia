//! Rebuild the final taper, preserving crossings with all earlier links.
use std::thread;

use xilem::kurbo::Rect;

use super::super::{Brush, DualBlend};
use super::{
    Link, Ribbon,
    raster::{draw_link, draw_link_dual},
};

// Small tails cost less to rasterize on the calling thread. Large tails
// split into disjoint bands without cloning artwork or changing blend order.
const MIN_PARALLEL_PIXELS: usize = 128 * 128;
const MAX_WORKERS: usize = 8;

// Maximum pressure and minimum speed bound the radius along the link.
// The Hermite centerline can depart from its chord by less than one chord
// length. Include fiber offsets and the antialiasing fringe in that bound.
pub(super) fn link_bounds(brush: Brush, &(_, a, b): &Link) -> Rect {
    let radius = brush.radius(
        a.sample.pressure.max(b.sample.pressure),
        a.sample.velocity.min(b.sample.velocity),
    );
    let margin = radius.max(0.5) + a.sample.position.distance(b.sample.position) + 2.;
    Rect::from_points(a.sample.position, b.sample.position)
        .inflate(margin, margin)
        .expand()
}

pub(crate) struct Tail {
    pub area: Rect,
    mask: Vec<u8>,
    mix: Option<Vec<u8>>,
}

impl Tail {
    pub fn coverage(&self, x: i32, y: i32) -> u8 {
        self.mask[(y - self.area.y0 as i32) as usize * self.area.width() as usize
            + (x - self.area.x0 as i32) as usize]
    }

    pub fn color_mix(&self, x: i32, y: i32) -> Option<u8> {
        let idx = (y - self.area.y0 as i32) as usize * self.area.width() as usize
            + (x - self.area.x0 as i32) as usize;
        self.mix.as_ref().map(|buf| buf[idx])
    }
}

impl Tail {
    pub(super) fn render(ribbon: &Ribbon, brush: Brush, area: Rect, finish: f64) -> Self {
        let pixels = area.width() as usize * area.height() as usize;
        let workers = if pixels >= MIN_PARALLEL_PIXELS {
            thread::available_parallelism().map_or(1, |count| {
                count
                    .get()
                    .min(MAX_WORKERS)
                    .min(pixels / MIN_PARALLEL_PIXELS)
            })
        } else {
            1
        };
        Self::render_bands(ribbon, brush, area, finish, workers)
    }

    pub(super) fn render_bands(
        ribbon: &Ribbon,
        brush: Brush,
        area: Rect,
        finish: f64,
        workers: usize,
    ) -> Self {
        let width = area.width() as usize;
        let height = area.height() as usize;
        let mut mask = vec![0; width * height];
        let mut mix = brush.tip.dual_color().then(|| vec![0; width * height]);
        if width == 0 || height == 0 {
            return Self { area, mask, mix };
        }

        if workers <= 1 {
            raster_band(ribbon, brush, area, finish, &mut mask, mix.as_deref_mut());
        } else {
            let band_height = height.div_ceil(workers);
            let band_pixels = width * band_height;
            thread::scope(|scope| {
                let mut mix_bands = mix.as_mut().map(|buffer| buffer.chunks_mut(band_pixels));
                for (index, band_mask) in mask.chunks_mut(band_pixels).enumerate() {
                    let band_mix = mix_bands.as_mut().and_then(Iterator::next);
                    let top = area.y0 + (index * band_height) as f64;
                    let bottom = (top + band_height as f64).min(area.y1);
                    let band = Rect::new(area.x0, top, area.x1, bottom);
                    scope.spawn(move || {
                        raster_band(ribbon, brush, band, finish, band_mask, band_mix)
                    });
                }
            });
        }
        Self { area, mask, mix }
    }
}

fn raster_band(
    ribbon: &Ribbon,
    brush: Brush,
    area: Rect,
    end_length: f64,
    mask: &mut [u8],
    mut mix: Option<&mut [u8]>,
) {
    let width = area.width() as usize;
    for (index, &(prev, a, b)) in ribbon.links.iter().enumerate() {
        if link_bounds(brush, &(prev, a, b)).intersect(area).area() == 0. {
            continue;
        }
        let finish = if index >= ribbon.leg_start {
            end_length
        } else {
            f64::INFINITY
        };
        if let Some(mix_buf) = mix.as_deref_mut() {
            draw_link_dual(brush, prev, a, b, area, finish, &mut |y, x, row| {
                let offset = (y - area.y0 as i32) as usize * width + (x - area.x0 as i32) as usize;
                for ((dst, dst_mix), &(src_a, src_m)) in mask[offset..]
                    .iter_mut()
                    .zip(mix_buf[offset..].iter_mut())
                    .zip(row)
                {
                    if brush.tip.spec().dual_blend == Some(DualBlend::Union) {
                        *dst = (*dst).max(src_a);
                        *dst_mix = (*dst_mix).max(src_m);
                    } else if src_a > *dst {
                        *dst = src_a;
                        *dst_mix = src_m;
                    }
                }
            });
        } else {
            draw_link(brush, prev, a, b, area, finish, &mut |y, x, row| {
                let offset = (y - area.y0 as i32) as usize * width + (x - area.x0 as i32) as usize;
                for (dst, &src) in mask[offset..].iter_mut().zip(row) {
                    *dst = (*dst).max(src);
                }
            });
        }
    }
}
