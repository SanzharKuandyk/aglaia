//! Per-pixel coverage for each footprint. Dry media additionally contact a paper heightmap.
use super::super::{
    Tip,
    dynamics::smoothstep,
    texture::{paper_height, pastel_height, pencil_height},
};
use super::{MAX_TOOTH_DEPTH, PENCIL_TOOTH_TRANSITION, Stamp, TOOTH_TRANSITION};

// Firm graphite still leaves a visible impression of the paper tooth.
const PENCIL_RESIDUAL_TOOTH: f64 = 0.55;

pub(crate) const FLAT_MAJOR_RATIO: f64 = 0.86;
pub(crate) const FLAT_MINOR_RATIO: f64 = 0.31;
pub(crate) const WEDGE_HARD_OFFSET: f64 = 0.28;
pub(crate) const WEDGE_ALONG_RATIO: f64 = 0.62;

// Seeded bristle offsets, relative half-widths and intensities across a bristle brush.
pub(crate) const BRISTLES: [(f64, f64, f64); 9] = [
    (-0.78, 0.14, 0.72),
    (-0.56, 0.17, 0.94),
    (-0.37, 0.13, 0.80),
    (-0.18, 0.19, 1.00),
    (0.02, 0.16, 0.96),
    (0.21, 0.18, 0.98),
    (0.41, 0.14, 0.88),
    (0.60, 0.16, 0.91),
    (0.80, 0.12, 0.68),
];

impl Stamp {
    #[inline(always)]
    pub(super) fn coverage(&self, dx: f64, dy: f64, x: i32, y: i32) -> u8 {
        let r = self.radius;
        let b = self.brush;
        let (along, across, d2) = if self.isotropic_circle {
            let d2 = dx * dx + dy * dy;
            if d2 > self.outer_r2 {
                return 0;
            }
            (dx, dy, d2)
        } else {
            let along = dx * self.cos + dy * self.sin;
            let across = -dx * self.sin + dy * self.cos;
            let ex = along * self.inv_ex;
            let ey = across * self.inv_ey;
            let d2 = ex * ex + ey * ey;
            if d2 > self.outer_r2 {
                return 0;
            }
            (along, across, d2)
        };
        let softness = self.softness;
        let roundness = self.roundness;
        let mut k = match b.tip {
            Tip::Air | Tip::Blender => {
                let falloff = (1. - d2 * self.inv_r2).max(0.);
                falloff * (1. - softness + softness * falloff)
            }
            Tip::Flat => {
                // Chisel width spans across the stroke so flat drags lay a broad, crisp ribbon.
                let major = across.abs();
                let minor = along.abs();
                ((r * FLAT_MAJOR_RATIO - major).min(r * FLAT_MINOR_RATIO * roundness - minor) + 0.5)
                    / (1. + r * 0.33 * softness)
            }
            Tip::Wedge => {
                // Asymmetric crease/fold profile: razor-crisp on +across,
                // creamy feathered roll-off across -across for cloth folds and shadows.
                let hard_edge = r * WEDGE_HARD_OFFSET;
                let hard_side = (hard_edge - across + 0.5).clamp(0., 1.);
                let soft_span = (r * (0.45 + 0.78 * softness)).max(1.);
                let soft_t = ((across + soft_span) / (hard_edge + soft_span)).clamp(0., 1.);
                let soft_side = soft_t * (0.35 + 0.65 * soft_t);
                let along_env = ((r * WEDGE_ALONG_RATIO * roundness - along.abs() + 0.5)
                    / (1. + r * 0.28 * softness))
                    .clamp(0., 1.);
                hard_side * soft_side * along_env
            }
            Tip::Bristle => {
                let length_falloff = ((r * 0.72 * roundness - along.abs() + 0.5)
                    / (1. + r * 0.4 * softness))
                    .clamp(0., 1.);
                if length_falloff <= 0. {
                    0.
                } else {
                    let norm_across = across / r.max(0.5);
                    let soft_k = 0.45 + 0.55 * softness;
                    let mut peak = 0.0_f64;
                    for &(offset, half_w, weight) in &BRISTLES {
                        let dist = (norm_across - offset).abs();
                        if dist < half_w {
                            let ridge =
                                ((half_w - dist) / (half_w * soft_k + 0.04)).min(1.) * weight;
                            peak = peak.max(ridge);
                        }
                    }
                    // Keep the bristle core cohesive while preserving fibrous ridges.
                    let body = ((r * 0.88 - across.abs() + 0.5) / (1. + r * 0.35 * softness))
                        .clamp(0., 1.);
                    length_falloff * (0.35 * body + 0.65 * peak)
                }
            }
            _ => (r + 0.5 - d2.sqrt()) * self.inv_soft_denom,
        }
        .clamp(0., 1.);
        if k <= 0. {
            return 0;
        }

        if b.grain > 0 {
            let height = match b.tip {
                Tip::Pencil => pencil_height(x, y, self.fine_tooth),
                Tip::Pastel => pastel_height(x, y),
                _ => paper_height(x, y),
            };
            if matches!(b.tip, Tip::Pencil | Tip::Pastel) {
                // Graphite and pastel only transfer where local pressure reaches past
                // the paper valley depth, naturally breaking up light touches and edges.
                let depth = (1. - height) * self.grain_scale * MAX_TOOTH_DEPTH;
                let reach = k * self.contact_reach;
                let contact = if b.tip == Tip::Pencil {
                    // A gradual contact band preserves faint deposits around the
                    // edge of paper valleys while deep valleys remain clean.
                    let transfer = smoothstep((reach - depth) / PENCIL_TOOTH_TRANSITION + 0.5);
                    let tooth = 1. - (1. - height) * self.grain_scale * PENCIL_RESIDUAL_TOOTH;
                    transfer * tooth
                } else {
                    ((reach - depth) * (1. / TOOTH_TRANSITION)).clamp(0., 1.)
                };
                k *= contact;
            } else {
                k *= 1. - (1. - height) * self.grain_scale;
            }
        }

        let raw = k * self.gain;
        // Break up 8-bit banding on soft brush falloffs without altering solid cores.
        if self.dither && raw > 0. && raw < 254.5 {
            const BAYER: [f64; 16] = [
                0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.,
            ];
            let dither = BAYER[((y & 3) * 4 + (x & 3)) as usize] * (1. / 16.) - 0.5;
            (raw + dither * 0.75).round().clamp(0., 255.) as u8
        } else {
            raw.round().clamp(0., 255.) as u8
        }
    }
}
