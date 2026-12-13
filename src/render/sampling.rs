//! One visible preview per source tile. Artwork and exports keep the original RGBA.
use std::sync::Arc;

use xilem::kurbo::Affine;
use xilem::peniko::{Blob, ImageAlphaType, ImageBrush, ImageData, ImageFormat, ImageQuality};

use crate::document::EDGE;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Sampling {
    block: u32,
    quality: ImageQuality,
}

impl Sampling {
    pub fn for_camera(camera: Affine, device_scale: f64) -> Self {
        // Camera axes have equal scale even after mirroring and rotation.
        let zoom = camera.determinant().abs().sqrt() * device_scale;
        // Reduce by powers of two until a display pixel covers fewer than
        // two preview texels on each axis. Pan never changes this choice.
        let mut block = 1;
        while block < EDGE && zoom * f64::from(block) <= 0.5 {
            block *= 2;
        }
        Self {
            block,
            quality: if zoom < 1. {
                ImageQuality::Medium
            } else {
                ImageQuality::Low
            },
        }
    }

    pub fn transform(self, tile: Affine) -> Affine {
        tile * Affine::scale(f64::from(self.block))
    }
}

pub(super) struct TileImage {
    // Retaining the source makes identity safe across undo and copy-on-write.
    source: Arc<Vec<u8>>,
    sampling: Sampling,
    pub brush: ImageBrush,
}

impl TileImage {
    pub fn new(source: &Arc<Vec<u8>>, sampling: Sampling) -> Self {
        let side = EDGE / sampling.block;
        let pixels = if sampling.block == 1 {
            source.clone()
        } else {
            Arc::new(reduce(source, sampling.block as usize))
        };
        let brush = ImageBrush::new(ImageData {
            data: Blob::new(pixels),
            width: side,
            height: side,
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
        })
        .with_quality(sampling.quality);
        Self {
            source: source.clone(),
            sampling,
            brush,
        }
    }

    pub fn matches(&self, source: &Arc<Vec<u8>>, sampling: Sampling) -> bool {
        self.sampling == sampling && Arc::ptr_eq(&self.source, source)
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
