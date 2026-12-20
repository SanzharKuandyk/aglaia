//! Paper heightmaps are deterministic in document coordinates.\n\n#[inline(always)]
fn cell_hash(x: i32, y: i32) -> f64 {
    let seed = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663);
    let value = (seed ^ (seed >> 11)).wrapping_mul(2654435761);
    f64::from(value >> 24) * (1. / 255.)
}

/// Bilinear smoothstep value noise on a `1 << shift` pixel lattice.
#[inline(always)]
fn smooth_noise(x: i32, y: i32, shift: u32) -> f64 {
    let mask = (1i32 << shift) - 1;
    let inv = 1. / f64::from(1u32 << shift);
    let gx = x >> shift;
    let gy = y >> shift;
    let fx = f64::from(x & mask) * inv;
    let fy = f64::from(y & mask) * inv;
    let ux = fx * fx * (3. - 2. * fx);
    let uy = fy * fy * (3. - 2. * fy);
    let n00 = cell_hash(gx, gy);
    let n10 = cell_hash(gx + 1, gy);
    let n01 = cell_hash(gx, gy + 1);
    let n11 = cell_hash(gx + 1, gy + 1);
    let top = n00 + (n10 - n00) * ux;
    let bot = n01 + (n11 - n01) * ux;
    top + (bot - top) * uy
}

/// Continuous paper heightmap in `[0.0, 1.0]` (`1.0` = raised peak, `0.0` = valley).
/// Combines smooth organic paper bumps (4 px and 2 px) with subtle micro-tooth.
#[inline(always)]
pub(super) fn paper_height(x: i32, y: i32) -> f64 {
    let raw = 0.50 * smooth_noise(x, y, 2)
        + 0.32 * smooth_noise(x + 17, y - 11, 1)
        + 0.18 * cell_hash(x, y);
    ((raw - 0.18) * (1. / 0.64)).clamp(0., 1.)
}

/// Fine graphite tooth for small tips, blending into the broader paper texture
/// as the nominal brush diameter grows. The pattern stays fixed on the paper.
#[inline(always)]
pub(super) fn pencil_height(x: i32, y: i32, fine_mix: f64) -> f64 {
    if fine_mix == 0. {
        return paper_height(x, y);
    }
    let raw = 0.28 * smooth_noise(x + 17, y - 11, 1) + 0.72 * cell_hash(x, y);
    let fine = ((raw - 0.12) * (1. / 0.76)).clamp(0., 1.);
    if fine_mix == 1. {
        return fine;
    }
    let coarse = paper_height(x, y);
    coarse + (fine - coarse) * fine_mix
}

/// Coarser cold-press heightmap (8 px, 4 px, 2 px) for chalk and pastel media.
#[inline(always)]
pub(super) fn pastel_height(x: i32, y: i32) -> f64 {
    let raw = 0.42 * smooth_noise(x, y, 3)
        + 0.38 * smooth_noise(x + 17, y - 11, 2)
        + 0.20 * smooth_noise(x - 7, y + 23, 1);
    ((raw - 0.18) * (1. / 0.64)).clamp(0., 1.)
}
