//! Coalesce high-rate pointer moves into at most one packet per display frame.
//! The first move after an idle tick flushes immediately for low start latency,
//! then subsequent moves accumulate until `on_anim_frame` (or capacity).
use std::mem;

use xilem::masonry::core::{EventCtx, UpdateCtx};

use crate::{
    brush::Stylus,
    config::{Desktop, Profile},
};

use super::{PointerAreaAction, PointerPacket};

pub(super) type Motion = MotionBatch<{ Desktop::MOTION_CAPACITY }>;

#[derive(Default)]
pub(super) struct MotionBatch<const CAPACITY: usize> {
    pending: Vec<PointerAreaAction>,
    stylus: Stylus,
    awaiting_frame: bool,
}

impl<const CAPACITY: usize> MotionBatch<CAPACITY> {
    pub(super) fn push(&mut self, ctx: &mut EventCtx<'_>, sample: PointerAreaAction) {
        self.push_with_stylus(ctx, sample, self.stylus);
    }

    pub(super) fn push_with_stylus(
        &mut self,
        ctx: &mut EventCtx<'_>,
        sample: PointerAreaAction,
        stylus: Stylus,
    ) {
        self.stylus = stylus;
        if self.enqueue(sample) {
            self.flush(ctx);
            ctx.request_anim_frame();
        }
    }

    // Flush the first move of an idle frame immediately, then hold subsequent
    // moves until `on_anim_frame` (unless the bounded buffer fills).
    fn enqueue(&mut self, sample: PointerAreaAction) -> bool {
        self.pending.push(sample);
        if !self.awaiting_frame || self.pending.len() >= CAPACITY {
            self.awaiting_frame = true;
            true
        } else {
            false
        }
    }

    pub(super) fn on_anim_frame(&mut self, ctx: &mut UpdateCtx<'_>) {
        if let Some(packet) = self.take() {
            ctx.submit_action::<PointerPacket>(packet);
            ctx.request_anim_frame();
        } else {
            self.awaiting_frame = false;
        }
    }

    pub(super) fn flush(&mut self, ctx: &mut EventCtx<'_>) {
        if let Some(packet) = self.take() {
            ctx.submit_action::<PointerPacket>(packet);
        }
    }

    pub(super) fn take(&mut self) -> Option<PointerPacket> {
        let stylus = self.stylus;
        match self.pending.len() {
            0 => None,
            1 => self
                .pending
                .pop()
                .map(|action| PointerPacket::Single(action, stylus)),
            _ => Some(PointerPacket::Motion(mem::take(&mut self.pending), stylus)),
        }
    }

    pub(super) fn finish(&mut self, ctx: &mut EventCtx<'_>, action: Option<PointerAreaAction>) {
        self.awaiting_frame = false;
        if let Some(action) = action {
            if matches!(action, PointerAreaAction::Cancelled) {
                self.pending.clear();
            }
            self.pending.push(action);
        }
        self.flush(ctx);
    }
}

#[test]
fn stationary_pressure_is_ordered_and_bursts_are_bounded() {
    use xilem::kurbo::Point;

    use PointerAreaAction::Moved;
    let sample = |pressure| Moved {
        point: Point::ORIGIN,
        pressure,
    };
    let mut motion = Motion::default();
    // First move of a fresh frame flushes immediately.
    assert!(motion.enqueue(sample(0.1)));
    assert!(matches!(motion.take(), Some(PointerPacket::Single(..))));
    // Subsequent moves in the same frame coalesce until the next frame tick.
    assert!(!motion.enqueue(sample(0.9)));
    assert!(!motion.enqueue(sample(0.3)));
    assert!(!motion.enqueue(sample(0.6)));
    let Some(PointerPacket::Motion(packet, _)) = motion.take() else {
        panic!("missing pressure samples");
    };
    let pressures: Vec<_> = packet
        .iter()
        .map(|event| {
            let Moved { pressure, .. } = event else {
                panic!("expected motion")
            };
            *pressure
        })
        .collect();
    assert_eq!(pressures, [0.9, 0.3, 0.6]);
    // Extreme bursts still flush at capacity.
    for n in 1..=Desktop::MOTION_CAPACITY {
        assert_eq!(motion.enqueue(sample(0.5)), n == Desktop::MOTION_CAPACITY);
    }
}

#[test]
fn specialized_batches_flush_at_their_own_limits() {
    use xilem::kurbo::Point;

    let sample = PointerAreaAction::Moved {
        point: Point::ORIGIN,
        pressure: 0.5,
    };
    let mut tiny = MotionBatch::<2>::default();
    let mut larger = MotionBatch::<8>::default();
    assert!(tiny.enqueue(sample));
    assert!(larger.enqueue(sample));
    tiny.take();
    larger.take();
    assert!(!tiny.enqueue(sample));
    assert!(!larger.enqueue(sample));
    assert!(tiny.enqueue(sample));
    assert!(!larger.enqueue(sample));
}
