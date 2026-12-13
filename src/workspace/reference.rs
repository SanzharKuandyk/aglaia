use std::path::Component;
use std::path::Prefix;
use std::{
    fs::{self, File},
    io::{Cursor, Read},
    path::PathBuf,
    sync::Arc,
};

#[cfg(test)]
use png::Encoder;
use png::{BitDepth, ColorType, Decoder, Limits, Transformations};
use xilem::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;
const MAX_PIXELS: u64 = 8 * 1024 * 1024;

pub fn load(path: PathBuf) -> Result<ImageData, String> {
    if !path.is_absolute() {
        return Err("Enter the full path to a PNG file".into());
    }
    #[cfg(windows)]
    if !matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    ) {
        return Err("Choose a PNG on a local drive".into());
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        return Err("Reference images must be PNG files".into());
    }

    let metadata = fs::metadata(&path).map_err(|_| "Cannot open reference PNG")?;
    if !metadata.is_file() {
        return Err("Choose a PNG file".into());
    }
    if metadata.len() > MAX_FILE_BYTES as u64 {
        return Err("Reference PNG exceeds 32 MiB".into());
    }

    let mut file = File::open(path).map_err(|_| "Cannot open reference PNG")?;
    let len = metadata.len() as usize;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| "Reference PNG is too large")?;
    bytes.resize(len, 0);
    file.read_exact(&mut bytes)
        .map_err(|_| "Cannot read reference PNG")?;
    if file
        .read(&mut [0])
        .map_err(|_| "Cannot read reference PNG")?
        != 0
    {
        return Err("Reference PNG changed while reading".into());
    }
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Result<ImageData, String> {
    let mut decoder = Decoder::new_with_limits(
        Cursor::new(bytes),
        Limits {
            bytes: 16 * 1024 * 1024,
        },
    );
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(Transformations::normalize_to_color8());

    let info = decoder
        .read_header_info()
        .map_err(|_| "Invalid reference PNG")?;
    let (width, height) = (info.width, info.height);
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || width > MAX_SIDE || height > MAX_SIDE || pixels > MAX_PIXELS {
        return Err("Reference PNG exceeds 8192 pixels per side or 8 Mi pixels total".into());
    }
    let rgba_len = pixels as usize * 4;
    let mut reader = decoder.read_info().map_err(|_| "Invalid reference PNG")?;
    if reader.info().animation_control.is_some() {
        return Err("Choose a still PNG for the reference card".into());
    }
    let size = reader
        .output_buffer_size()
        .filter(|&bytes| bytes <= rgba_len)
        .ok_or("Unsupported reference PNG format")?;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(size)
        .map_err(|_| "Reference PNG is too large")?;
    samples.resize(size, 0);
    let frame = reader
        .next_frame(&mut samples)
        .map_err(|_| "Cannot decode reference PNG")?;
    reader.finish().map_err(|_| "Invalid reference PNG")?;
    if frame.bit_depth != BitDepth::Eight || frame.width != width || frame.height != height {
        return Err("Unsupported reference PNG format".into());
    }
    let channels = frame.color_type.samples();
    if frame.buffer_size() != size || size != pixels as usize * channels {
        return Err("Invalid reference PNG dimensions".into());
    }

    // Expand in place from the end to avoid a second full-size pixel buffer.
    if frame.color_type != ColorType::Rgba {
        samples
            .try_reserve_exact(rgba_len - size)
            .map_err(|_| "Reference PNG is too large")?;
        samples.resize(rgba_len, 0);
        for index in (0..pixels as usize).rev() {
            let at = index * channels;
            let pixel = match frame.color_type {
                ColorType::Grayscale => [samples[at], samples[at], samples[at], 255],
                ColorType::GrayscaleAlpha => {
                    [samples[at], samples[at], samples[at], samples[at + 1]]
                }
                ColorType::Rgb => [samples[at], samples[at + 1], samples[at + 2], 255],
                _ => return Err("Unsupported reference PNG format".into()),
            };
            samples[index * 4..index * 4 + 4].copy_from_slice(&pixel);
        }
    }

    Ok(ImageData {
        data: Blob::new(Arc::new(samples)),
        width,
        height,
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_grayscale_alpha_into_straight_rgba() {
        let mut png = Vec::new();
        let mut encoder = Encoder::new(&mut png, 2, 1);
        encoder.set_color(ColorType::GrayscaleAlpha);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[64, 128, 200, 0])
            .unwrap();
        let image = decode(&png).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.data.as_ref(), &[64, 64, 64, 128, 200, 200, 200, 0]);
    }
}
