//! An image layer keeps its original straight-alpha pixels. Moving, rotating
//! and scaling only change the placement, so repeated edits never blur it.

use xilem::{
    kurbo::{Affine, Point, Rect},
    peniko::{ImageAlphaType, ImageData, ImageFormat},
};

use super::{MAX_SIDE, WORLD_LIMIT};

const MAX_PIXELS: u64 = 8 * 1024 * 1024;
pub const MIN_SCALE: f64 = 1. / MAX_SIDE as f64;
pub const MAX_SCALE: f64 = 256.;

pub fn rgba_len(width: u32, height: u32) -> Option<usize> {
    let pixels = u64::from(width) * u64::from(height);
    (width <= MAX_SIDE && height <= MAX_SIDE && (1..=MAX_PIXELS).contains(&pixels))
        .then(|| pixels as usize * 4)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub center: Point,
    pub scale: f64,
    pub angle: f64,
}

#[derive(Clone, Debug)]
pub struct PlacedImage {
    pub data: ImageData,
    pub placement: Placement,
}

impl PlacedImage {
    pub fn centered(data: ImageData, frame: Rect) -> Self {
        let scale = (frame.width() / data.width as f64)
            .min(frame.height() / data.height as f64)
            .min(1.);
        let mut center = frame.center();
        // Align source pixels to document pixels even on odd-sized canvases.
        if scale == 1. {
            let half = Point::new(data.width as f64, data.height as f64).to_vec2() * 0.5;
            center = (center - half).floor() + half;
        }
        Self {
            data,
            placement: Placement {
                center,
                scale,
                angle: 0.,
            },
        }
    }

    pub fn rect(&self) -> Rect {
        Rect::new(0., 0., self.data.width as f64, self.data.height as f64)
    }

    pub fn transform(&self) -> Affine {
        self.transform_for(self.placement)
    }

    /// Build the document transform for a specific placement without cloning the image.
    pub fn transform_for(&self, p: Placement) -> Affine {
        Affine::translate(p.center.to_vec2())
            * Affine::rotate(p.angle)
            * Affine::scale(p.scale)
            * Affine::translate(-self.rect().center().to_vec2())
    }

    pub fn valid(&self) -> bool {
        let p = self.placement;
        self.data.format == ImageFormat::Rgba8
            && self.data.alpha_type == ImageAlphaType::Alpha
            && rgba_len(self.data.width, self.data.height) == Some(self.data.data.len())
            && (MIN_SCALE..=MAX_SCALE).contains(&p.scale)
            && p.angle.is_finite()
            && p.center.is_finite()
            && {
                let r = self.transform().transform_rect_bbox(self.rect());
                [r.x0, r.y0, r.x1, r.y1]
                    .into_iter()
                    .all(|v| v.abs() <= WORLD_LIMIT as f64)
            }
    }

    /// Export, picking and rasterization use the same pixel-center convention.
    /// Interpolate premultiplied colors so transparent pixels don't tint edges.
    pub fn sample(&self, point: Point) -> [u8; 4] {
        if !self.rect().contains(point) {
            return [0; 4];
        }
        let w = self.data.width as usize;
        let h = self.data.height as usize;
        let x = (point.x - 0.5).max(0.);
        let y = (point.y - 0.5).max(0.);
        let (left, top) = (x as usize, y as usize);
        let (u, v) = (x.fract(), y.fract());
        let bytes = self.data.data.as_ref();
        let mut rgb = [0.; 3];
        let mut alpha = 0.;
        for (row, wy) in [(top, 1. - v), ((top + 1).min(h - 1), v)] {
            for (col, wx) in [(left, 1. - u), ((left + 1).min(w - 1), u)] {
                let index = (row * w + col) * 4;
                let weight = wx * wy * bytes[index + 3] as f64;
                alpha += weight;
                for channel in 0..3 {
                    rgb[channel] += weight * bytes[index + channel] as f64;
                }
            }
        }
        if alpha < 0.5 {
            return [0; 4];
        }
        let [r, g, b] = rgb.map(|c| (c / alpha).round() as u8);
        [r, g, b, alpha.round() as u8]
    }
}
