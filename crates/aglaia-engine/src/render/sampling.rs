//! One visible preview per source tile or placed image. Artwork and exports keep the original RGBA.
use std::sync::Arc;

use xilem::kurbo::Affine;
use xilem::peniko::{Blob, ImageAlphaType, ImageBrush, ImageData, ImageFormat, ImageQuality};

use crate::document::EDGE;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Sampling {
    pub(super) block: u32,
    pub(super) quality: ImageQuality,
}

impl Sampling {
    pub fn for_camera(camera: Affine, device_scale: f64) -> Self {
        let coeffs = camera.as_coeffs();
        // Camera axes have equal scale even after mirroring and rotation.
        let zoom = camera.determinant().abs().sqrt() * device_scale;
        let rotated = coeffs[1].abs() > 1e-5 || coeffs[2].abs() > 1e-5;
        // Reduce by powers of two until a display pixel covers fewer than
        // two preview texels on each axis. Pan never changes this choice.
        let mut block = 1;
        while block < EDGE && zoom * f64::from(block) <= 0.5 {
            block *= 2;
        }
        // Keep nearest-neighbor only for unrotated exact 1:1 or pixel-inspection zoom.
        // Rotated views and fractional zooms filter smoothly to avoid stair-stepping.
        let crisp_pixels = !rotated && (zoom >= 3. || (zoom - 1.).abs() < 1e-3);
        Self {
            block,
            quality: if crisp_pixels {
                ImageQuality::Low
            } else {
                ImageQuality::Medium
            },
        }
    }

    pub fn transform(self, tile: Affine) -> Affine {
        tile * Affine::scale(f64::from(self.block))
    }
}

pub(super) struct TileImage {
    // Retaining the source makes identity safe across undo and copy-on-write.
    // Caching visited mip blocks avoids re-reducing tiles when zooming back and forth.
    source: Arc<Vec<u8>>,
    levels: Vec<(u32, ImageData)>,
    sampling: Sampling,
    pub brush: ImageBrush,
}

impl TileImage {
    pub fn new(source: &Arc<Vec<u8>>, sampling: Sampling) -> Self {
        let image = Self::build_level(source, sampling.block);
        let brush = ImageBrush::new(image.clone()).with_quality(sampling.quality);
        Self {
            source: source.clone(),
            levels: vec![(sampling.block, image)],
            sampling,
            brush,
        }
    }

    pub fn update(&mut self, source: &Arc<Vec<u8>>, sampling: Sampling) {
        if !Arc::ptr_eq(&self.source, source) {
            *self = Self::new(source, sampling);
            return;
        }
        if self.sampling == sampling {
            return;
        }
        let image = if let Some((_, cached)) = self
            .levels
            .iter()
            .find(|(block, _)| *block == sampling.block)
        {
            cached.clone()
        } else {
            let built = Self::build_level(&self.source, sampling.block);
            self.levels.push((sampling.block, built.clone()));
            built
        };
        self.sampling = sampling;
        self.brush = ImageBrush::new(image).with_quality(sampling.quality);
    }

    fn build_level(source: &Arc<Vec<u8>>, block: u32) -> ImageData {
        let side = EDGE / block;
        let pixels = if block == 1 {
            source.clone()
        } else {
            Arc::new(reduce(source, block as usize))
        };
        ImageData {
            data: Blob::new(pixels),
            width: side,
            height: side,
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
        }
    }
}

/// Cached premultiplied downsampled mip levels for a placed image layer.
pub(super) struct PlacedMip {
    source_id: u64,
    levels: Vec<(u32, ImageData)>,
    block: u32,
    quality: ImageQuality,
    pub brush: ImageBrush,
}

impl PlacedMip {
    pub fn new(source: &ImageData, sampling: Sampling) -> Self {
        let block = Self::clamp_block(source, sampling.block);
        let image = if block <= 1 {
            source.clone()
        } else {
            reduce_image(source, block)
        };
        let quality = Self::filter_quality(sampling.quality);
        let brush = ImageBrush::new(image.clone()).with_quality(quality);
        Self {
            source_id: source.data.id(),
            levels: vec![(block, image)],
            block,
            quality,
            brush,
        }
    }

    pub fn block(&self) -> u32 {
        self.block
    }

    pub fn update(&mut self, source: &ImageData, sampling: Sampling) {
        if self.source_id != source.data.id() {
            *self = Self::new(source, sampling);
            return;
        }
        let block = Self::clamp_block(source, sampling.block);
        let quality = Self::filter_quality(sampling.quality);
        if self.block == block && self.quality == quality {
            return;
        }
        let image = if let Some((_, cached)) = self.levels.iter().find(|(b, _)| *b == block) {
            cached.clone()
        } else {
            // Build from the nearest cached finer mip when available to avoid rescanning full pixels.
            let built = if block <= 1 {
                source.clone()
            } else if let Some((prev_block, prev_img)) = self
                .levels
                .iter()
                .filter(|(b, _)| {
                    *b < block
                        && block.is_multiple_of(*b)
                        && source.width.is_multiple_of(*b)
                        && source.height.is_multiple_of(*b)
                })
                .max_by_key(|(b, _)| *b)
            {
                reduce_image(prev_img, block / prev_block)
            } else {
                reduce_image(source, block)
            };
            self.levels.push((block, built.clone()));
            built
        };
        self.block = block;
        self.quality = quality;
        self.brush = ImageBrush::new(image).with_quality(quality);
    }

    fn filter_quality(requested: ImageQuality) -> ImageQuality {
        if requested == ImageQuality::Low {
            ImageQuality::Low
        } else {
            ImageQuality::Medium
        }
    }

    fn clamp_block(source: &ImageData, requested: u32) -> u32 {
        let max_block = source.width.min(source.height).max(1);
        let mut block = requested.min(max_block);
        if block > 1 && !block.is_power_of_two() {
            block = block.next_power_of_two() / 2;
        }
        block.max(1)
    }
}

fn reduce_image(source: &ImageData, block: u32) -> ImageData {
    let block = block as usize;
    let sw = source.width as usize;
    let sh = source.height as usize;
    let dw = sw.div_ceil(block);
    let dh = sh.div_ceil(block);
    let bytes = source.data.as_ref();
    let mut output = Vec::with_capacity(dw * dh * 4);
    for ty in 0..dh {
        let y0 = ty * block;
        let y1 = (y0 + block).min(sh);
        for tx in 0..dw {
            let x0 = tx * block;
            let x1 = (x0 + block).min(sw);
            let area = ((x1 - x0) * (y1 - y0)) as u32;
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                let row = y * sw * 4;
                for x in x0..x1 {
                    let i = row + x * 4;
                    let a = u32::from(bytes[i + 3]);
                    sum[0] += u32::from(bytes[i]) * a;
                    sum[1] += u32::from(bytes[i + 1]) * a;
                    sum[2] += u32::from(bytes[i + 2]) * a;
                    sum[3] += a;
                }
            }
            let weight = sum[3];
            let alpha = (weight + area / 2) / area;
            if alpha == 0 {
                output.extend_from_slice(&[0; 4]);
            } else {
                for value in &sum[..3] {
                    output.push(((value + weight / 2) / weight) as u8);
                }
                output.push(alpha as u8);
            }
        }
    }
    ImageData {
        data: Blob::new(Arc::new(output)),
        width: dw as u32,
        height: dh as u32,
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
    }
}

// Average premultiplied coverage, then convert back to straight RGBA.
// A transparent neighbor must not tint a hairline or an eraser edge.
fn reduce(source: &[u8], block: usize) -> Vec<u8> {
    const SIDE: usize = EDGE as usize;
    const CHANNELS: usize = 4;
    const ROW: usize = SIDE * CHANNELS;
    // Every reduction level must divide the tile and the largest weighted
    // channel sum (area × 255 × 255) must fit in a u32.
    const _: () = assert!(EDGE.is_power_of_two() && EDGE * EDGE <= u32::MAX / (255 * 255));
    let area = (block * block) as u32;
    let mut output = Vec::with_capacity(source.len() / area as usize);
    for rows in source.chunks_exact(ROW * block) {
        for start in (0..ROW).step_by(block * CHANNELS) {
            let mut sum = [0u32; CHANNELS];
            for row in rows.as_chunks::<ROW>().0 {
                for pixel in row[start..start + block * CHANNELS]
                    .as_chunks::<CHANNELS>()
                    .0
                {
                    let alpha = u32::from(pixel[3]);
                    for c in 0..3 {
                        sum[c] += u32::from(pixel[c]) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let weight = sum[3];
            let alpha = (weight + area / 2) / area;
            if alpha == 0 {
                output.extend_from_slice(&[0; CHANNELS]);
            } else {
                for value in &sum[..3] {
                    output.push(((value + weight / 2) / weight) as u8);
                }
                output.push(alpha as u8);
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use crate::document::TILE_BYTES;

    use super::*;

    #[test]
    fn reduction_preserves_hue_and_accounts_for_dpi() {
        let camera = Affine::rotate(0.4) * Affine::scale_non_uniform(-0.24, 0.24);
        assert_eq!(Sampling::for_camera(camera, 1.).block, 4);
        assert_eq!(Sampling::for_camera(camera, 2.).block, 2);
        assert_eq!(
            Sampling::for_camera(Affine::rotate(0.3) * Affine::scale(2.), 1.).quality,
            ImageQuality::Medium
        );
        assert_eq!(
            Sampling::for_camera(Affine::scale(4.), 1.).quality,
            ImageQuality::Low
        );
        let src = [30, 90, 210, 255, 255, 0, 0, 0].repeat(TILE_BYTES / 8);
        for block in [2, 4, 8, EDGE as usize] {
            let dst = reduce(&src, block);
            assert_eq!(dst.len(), TILE_BYTES / (block * block));
            assert!(
                dst.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [30, 90, 210, 128])
            );
        }
    }
}
