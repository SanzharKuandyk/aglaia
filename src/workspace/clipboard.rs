//! Read only explicitly requested image formats. Do not interpret clipboard
//! text, paths or HTML as a request to load a file or contact a server.

#[cfg(any(windows, test))]
use std::sync::Arc;

#[cfg(windows)]
use clipboard_win::{
    Clipboard,
    formats::{CF_DIB, CF_DIBV5},
    raw,
};
use xilem::peniko::ImageData;
#[cfg(any(windows, test))]
use xilem::peniko::{Blob, ImageAlphaType, ImageFormat};

#[cfg(any(windows, test))]
use crate::document::image::rgba_len;

#[cfg(windows)]
use super::reference;

#[cfg(not(windows))]
pub fn read() -> Result<ImageData, String> {
    Err("Image paste is currently available on Windows".into())
}

#[cfg(windows)]
pub fn read() -> Result<ImageData, String> {
    const OPEN_ATTEMPTS: usize = 10;
    let png = ["PNG", "image/png"].map(|name| raw::register_format(name).map(|id| id.get()));
    let clipboard =
        Clipboard::new_attempts(OPEN_ATTEMPTS).map_err(|_| "Clipboard is busy. Try again.")?;
    let format = png
        .into_iter()
        .flatten()
        .chain([CF_DIBV5, CF_DIB])
        .find(|&format| raw::is_format_avail(format))
        .ok_or("Copy an image first, then paste it here")?;
    let bitmap = matches!(format, CF_DIB | CF_DIBV5);
    // Allow the largest bitmap header and DWORD alignment of the allocation.
    let limit = reference::MAX_FILE_BYTES + if bitmap { 128 } else { 0 };
    let size = raw::size(format)
        .ok_or("Cannot read the clipboard image")?
        .get();
    if size > limit {
        return Err("Clipboard image exceeds 32 MiB".into());
    }
    let mut data = vec![0; size];
    let len = raw::get(format, &mut data).map_err(|_| "Cannot read the clipboard image")?;
    drop(clipboard);
    data.truncate(len);
    if bitmap {
        decode_dib(&data)
    } else {
        reference::decode(&data)
    }
}

/// Packed Windows DIBs have no BMP file header. Positive heights mean rows
/// run bottom to top. Each row starts on a four-byte boundary.
#[cfg(any(windows, test))]
fn decode_dib(bytes: &[u8]) -> Result<ImageData, String> {
    const INVALID: &str = "Invalid clipboard bitmap";
    const UNSUPPORTED: &str = "Copy the image as PNG or a 24/32-bit bitmap";
    const RGB: u32 = 0;
    const BITFIELDS: u32 = 3;
    let word = |start: usize| -> Result<u32, &'static str> {
        Ok(u32::from_le_bytes(
            bytes
                .get(start..start + 4)
                .ok_or(INVALID)?
                .try_into()
                .unwrap(),
        ))
    };
    let header = word(0)? as usize;
    if !matches!(header, 40 | 52 | 56 | 108 | 124) || bytes.len() < header || word(32)? != 0 {
        return Err(UNSUPPORTED.into());
    }
    let width = word(4)?;
    let signed_height = word(8)? as i32;
    let height = signed_height.unsigned_abs();
    let length =
        rgba_len(width, height).ok_or("Image exceeds 8192 px per side or 8 Mi pixels total")?;
    let planes = word(12)? as u16;
    let bits = word(12)? >> 16;
    let encoding = word(16)?;
    if planes != 1 || !matches!((bits, encoding), (24 | 32, RGB) | (32, BITFIELDS)) {
        return Err(UNSUPPORTED.into());
    }
    if encoding == BITFIELDS && [word(40)?, word(44)?, word(48)?] != [0xff0000, 0xff00, 0xff] {
        return Err(UNSUPPORTED.into());
    }
    let alpha_mask = if header >= 56 && bits == 32 {
        word(52)?
    } else {
        0
    };
    if !matches!(alpha_mask, 0 | 0xff000000) {
        return Err(UNSUPPORTED.into());
    }
    let offset = if header == 40 && encoding == BITFIELDS {
        52
    } else {
        header
    };
    let pixel_bytes = bits as usize / 8;
    let row_bytes = width as usize * pixel_bytes;
    let stride = row_bytes.next_multiple_of(4);
    let rows = bytes
        .get(offset..offset + stride * height as usize)
        .ok_or(INVALID)?;
    let mut rgba = Vec::with_capacity(length);
    for y in 0..height as usize {
        let row = if signed_height < 0 {
            y
        } else {
            height as usize - 1 - y
        };
        let start = row * stride;
        for pixel in rows[start..start + row_bytes].chunks_exact(pixel_bytes) {
            // BI_RGB's fourth byte is padding, often all zero in screenshots.
            let alpha = if alpha_mask != 0 { pixel[3] } else { 255 };
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], alpha]);
        }
    }
    Ok(ImageData {
        width,
        height,
        data: Blob::new(Arc::new(rgba)),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
    })
}

#[cfg(test)]
mod tests {
    use super::decode_dib;

    fn bitmap(header: usize, height: i32, bits: u16) -> Vec<u8> {
        let mut bytes = vec![0; header];
        bytes[..4].copy_from_slice(&(header as u32).to_le_bytes());
        bytes[4] = 1;
        bytes[8..12].copy_from_slice(&height.to_le_bytes());
        bytes[12] = 1;
        bytes[14..16].copy_from_slice(&bits.to_le_bytes());
        bytes
    }

    #[test]
    fn padded_bottom_up_and_top_down_bitmaps() {
        let mut bytes = bitmap(40, 2, 24);
        bytes.extend([3, 2, 1, 0, 6, 5, 4, 0]);
        assert_eq!(
            decode_dib(&bytes).unwrap().data.as_ref(),
            &[4, 5, 6, 255, 1, 2, 3, 255]
        );
        let mut bytes = bitmap(124, -1, 32);
        bytes[16] = 3;
        bytes[42] = 255;
        bytes[45] = 255;
        bytes[48] = 255;
        bytes[55] = 255;
        bytes.extend([30, 20, 10, 90]);
        assert_eq!(decode_dib(&bytes).unwrap().data.as_ref(), &[10, 20, 30, 90]);
        for end in 0..bytes.len() {
            assert!(decode_dib(&bytes[..end]).is_err());
        }
        bytes[8..12].copy_from_slice(&i32::MIN.to_le_bytes());
        assert!(decode_dib(&bytes).is_err());
    }
}
