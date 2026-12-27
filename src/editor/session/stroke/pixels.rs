//! Paint into straight RGBA8 pixels, respecting transparent-pixel locking.
use crate::brush::over;

pub(in crate::editor::session) fn mix_rgb(
    primary: [u8; 4],
    secondary: [u8; 4],
    mix: u8,
) -> [u8; 3] {
    let m = u32::from(mix);
    let inv = 255 - m;
    [
        ((u32::from(primary[0]) * inv + u32::from(secondary[0]) * m + 127) / 255) as u8,
        ((u32::from(primary[1]) * inv + u32::from(secondary[1]) * m + 127) / 255) as u8,
        ((u32::from(primary[2]) * inv + u32::from(secondary[2]) * m + 127) / 255) as u8,
    ]
}

pub(in crate::editor::session) fn paint_pixel(
    ink: [u8; 4],
    dst: [u8; 4],
    alpha_locked: bool,
) -> [u8; 4] {
    if !alpha_locked {
        return over(ink, dst);
    }
    let [r, g, b, alpha] = dst;
    if alpha == 0 {
        return dst;
    }
    let mut result = over(ink, [r, g, b, 255]);
    result[3] = alpha;
    result
}
