//! Graphite deposition is limited by local contact with paper. A flow dab
//! already contains that contact fraction, so recovering its saturation limit
//! keeps the tooth visible when multiple impressions overlap.

use crate::brush::Brush;

pub(super) fn ceiling(
    brush: Brush,
    deposit: u8,
    pressure_ceiling: u8,
    original: [u8; 4],
    ink: [u8; 4],
    alpha_locked: bool,
) -> u8 {
    let flow = u32::from(brush.flow.max(1));
    let local = ((u32::from(deposit) * u32::from(brush.opacity) + flow / 2) / flow)
        .min(u32::from(pressure_ceiling)) as u8;

    // For the same graphite color, reserve only the remaining density. This
    // avoids dark beads where a new stroke starts over an existing sketch.
    if !alpha_locked && original[3] > 0 && original[..3] == ink[..3] {
        let remaining = u32::from(255 - original[3]);
        if remaining == 0 {
            return 0;
        }
        return (u32::from(local.saturating_sub(original[3])) * 255 / remaining) as u8;
    }
    local
}
