/// Source over destination, keeping straight RGBA8 in storage.
pub fn over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    if src[3] == 255 || dst[3] == 0 {
        return src;
    }
    let a = src[3] as u32 * 255;
    let b = dst[3] as u32 * (255 - src[3] as u32);
    let mut out = [0; 4];
    for i in 0..3 {
        out[i] = ((src[i] as u32 * a + dst[i] as u32 * b + (a + b) / 2) / (a + b)) as u8
    }
    out[3] = ((a + b + 127) / 255) as u8;
    out
}

pub(super) fn dab_hash(seed: u32) -> f64 {
    let x = seed.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((x >> ((x >> 28).wrapping_add(4))) ^ x).wrapping_mul(277803737);
    f64::from((w ^ (w >> 22)) >> 8) / f64::from((1u32 << 24) - 1)
}

/// Deterministic warm/cool & value jitter per dab for organic painterly brushwork.
pub(crate) fn jitter_ink(ink: [u8; 4], strength: u8, seed: u32) -> [u8; 4] {
    if strength == 0 || ink[3] == 0 {
        return ink;
    }
    let scale = f64::from(strength) / 100.;
    let warm = (dab_hash(seed ^ 0x9E37_79B9) - 0.5) * 34. * scale;
    let tint = (dab_hash(seed ^ 0x85EB_CA6B) - 0.5) * 20. * scale;
    let value = (dab_hash(seed ^ 0xC2B2_AE35) - 0.5) * 24. * scale;
    [
        (f64::from(ink[0]) + warm + value).round().clamp(0., 255.) as u8,
        (f64::from(ink[1]) + tint + value).round().clamp(0., 255.) as u8,
        (f64::from(ink[2]) - warm + value).round().clamp(0., 255.) as u8,
        ink[3],
    ]
}
