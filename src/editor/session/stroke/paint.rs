//! Route ordered samples through the appropriate brush geometry and pigment path.
use crate::{
    brush::{Sample, SpanStep, Tip, jitter_ink},
    document::Document,
    editor::MAX_SEGMENT_PX,
};

use super::super::oklab::mix_oklab_premul;
use super::{
    Stroke,
    rows::RowPainter,
    wet::{BLENDER_PULL_RATE, WET_DILUTION_BOOST, WET_PULL_RATE, WET_RECHARGE_RATE, sample_pickup},
};

impl Stroke {
    pub fn paint(&mut self, doc: &mut Document, to: Sample) -> Result<(), &'static str> {
        if self
            .last
            .is_some_and(|last| last.position.distance(to.position) > MAX_SEGMENT_PX)
        {
            return Err("Stroke segment too long. Zoom in and retry.");
        }
        let bounds = doc.paint_bounds();
        let layer = doc.layer_mut(self.layer);
        let alpha_locked = layer.alpha_locked;
        let erasing = self.brush.ink[3] == 0;
        if alpha_locked && erasing {
            return Ok(());
        }
        let brush = self.brush;
        let is_wet = !erasing && brush.is_wet();
        let is_blender = !erasing && brush.tip == Tip::Blender;
        let is_flow = !erasing && !is_wet && brush.flow < 100;
        let max_alpha = ((u32::from(brush.opacity) * 255 + 50) / 100) as u8;
        let mut dab_max_alpha = brush.pressure_alpha_ceiling(to.pressure);
        let mut active_ink = brush.ink;
        let mut active_pickup = self.pickup;
        let jitter = brush.jitter;
        let wet_amount = f64::from(brush.wet) / 100.;
        let mut rows = RowPainter {
            brush,
            secondary_ink: self.secondary_ink,
            alpha_locked,
            erasing,
            is_wet,
            is_blender,
            is_flow,
            full: false,
            clip: &self.clip,
            before: &mut self.before,
            coverage: &mut self.coverage,
            dual_mix: &mut self.dual_mix,
            pool: &mut self.pool,
            tile_count: &mut self.tile_count,
        };

        if brush.tip.dual_color() && !erasing {
            self.ribbon
                .extend_dual(brush, to, bounds, &mut |y, x, values| {
                    rows.dual(layer, y, x, values);
                })?;
        } else if brush.tip.directional() && !erasing {
            self.ribbon.extend(brush, to, bounds, &mut |y, x, values| {
                rows.single(layer, y, x, values, active_ink, active_pickup, max_alpha);
            })?;
        } else {
            if self.last.is_some_and(|last| {
                last.position == to.position && last.pressure == to.pressure && last.tilt == to.tilt
            }) {
                return Ok(());
            }
            brush.spans(self.last, to, bounds, &mut self.stamps, |step| match step {
                SpanStep::Dab(dab) => {
                    dab_max_alpha = brush.pressure_alpha_ceiling(dab.pressure);
                    let base_ink = if jitter > 0 && !erasing {
                        jitter_ink(brush.ink, jitter, dab.seed)
                    } else {
                        brush.ink
                    };
                    if is_wet {
                        let sampled = sample_pickup(layer, dab.center, dab.radius);
                        let ink_p = [
                            f64::from(base_ink[0]) / 255.,
                            f64::from(base_ink[1]) / 255.,
                            f64::from(base_ink[2]) / 255.,
                            1.,
                        ];
                        // Light pressure dilutes wet brushes into soft canvas blending;
                        // firmer pressure loads fresh pigment for single-brush blending.
                        let press = dab.pressure.clamp(0.05, 1.);
                        let diluted_wet = (wet_amount
                            + (1. - press) * WET_DILUTION_BOOST * wet_amount)
                            .clamp(0., 0.98);
                        let next_pickup = match active_pickup {
                            None => {
                                if is_blender {
                                    sampled
                                } else {
                                    let mix = diluted_wet * sampled[3];
                                    mix_oklab_premul(ink_p, sampled, mix)
                                }
                            }
                            Some(prev) => {
                                if is_blender {
                                    mix_oklab_premul(prev, sampled, BLENDER_PULL_RATE)
                                } else {
                                    let pull = diluted_wet * WET_PULL_RATE * sampled[3];
                                    let pulled = mix_oklab_premul(prev, sampled, pull);
                                    let charge = (1. - diluted_wet)
                                        * WET_RECHARGE_RATE
                                        * (0.25 + 0.75 * press);
                                    mix_oklab_premul(pulled, ink_p, charge)
                                }
                            }
                        };
                        active_pickup = Some(next_pickup);
                        if !is_blender {
                            let a = next_pickup[3].max(1e-4);
                            active_ink = [
                                ((next_pickup[0] / a) * 255.).round().clamp(0., 255.) as u8,
                                ((next_pickup[1] / a) * 255.).round().clamp(0., 255.) as u8,
                                ((next_pickup[2] / a) * 255.).round().clamp(0., 255.) as u8,
                                255,
                            ];
                        }
                    } else {
                        active_ink = base_ink;
                    }
                }
                SpanStep::Row { y, x, alpha } => {
                    rows.single(layer, y, x, alpha, active_ink, active_pickup, dab_max_alpha)
                }
            });
            self.pickup = active_pickup;
        }
        self.last = Some(to);
        if rows.full {
            Err("Tile limit reached. Stroke reverted.")
        } else {
            Ok(())
        }
    }
}
