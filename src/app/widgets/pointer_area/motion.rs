//! Limit how often high-rate input asks Xilem to rebuild. Each packet keeps
//! its samples in order, including pressure changes at the same position.
use std::{
    mem,
    time::{Duration, Instant},
};

use xilem::masonry::core::EventCtx;

use crate::{
    brush::Stylus,
    config::{Desktop, Profile},
};

use super::{PointerAreaAction, PointerPacket};

pub(super) type Motion = MotionBatch<{ Desktop::MOTION_CAPACITY }, { Desktop::MOTION_INTERVAL_US }>;

#[derive(Default)]
pub(super) struct MotionBatch<const CAPACITY: usize, const INTERVAL_US: u64> {
    pending: Vec<PointerAreaAction>,
    stylus: Stylus,
    last_send: Option<Instant>,
}

impl<const CAPACITY: usize, const INTERVAL_US: u64> MotionBatch<CAPACITY, INTERVAL_US> {
    // Masonry delivers animation actions after presentation. Flush sustained
    // input sooner to keep the displayed stroke close to the cursor.
    const INTERVAL: Duration = Duration::from_micros(INTERVAL_US);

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
        if self.enqueue(sample, Instant::now()) {
            self.flush(ctx);
        } else if self.pending.len() == 1 {
            // A stationary pen may never send another move.
            ctx.request_anim_frame();
        }
    }

    // Return true when this sample completes an immediate packet.
    fn enqueue(&mut self, sample: PointerAreaAction, now: Instant) -> bool {
        self.pending.push(sample);
        if self.pending.len() >= CAPACITY
            || self
                .last_send
                .is_none_or(|t| now.duration_since(t) >= Self::INTERVAL)
        {
            self.last_send = Some(now);
            true
        } else {
            false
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
        self.last_send = None;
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
    let start = Instant::now();
    assert!(motion.enqueue(sample(0.1), start));
    assert!(matches!(motion.take(), Some(PointerPacket::Single(..))));
    assert!(!motion.enqueue(sample(0.9), start));
    assert!(!motion.enqueue(sample(0.3), start));
    assert!(motion.enqueue(sample(0.6), start + Motion::INTERVAL));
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
    for n in 1..=Desktop::MOTION_CAPACITY {
        assert_eq!(
            motion.enqueue(sample(0.5), start + Motion::INTERVAL),
            n == Desktop::MOTION_CAPACITY
        );
    }
}

#[test]
fn specialized_batches_flush_at_their_own_limits() {
    use xilem::kurbo::Point;

    let sample = PointerAreaAction::Moved {
        point: Point::ORIGIN,
        pressure: 0.5,
    };
    let mut tiny = MotionBatch::<2, 500>::default();
    let mut larger = MotionBatch::<8, 1000>::default();
    let start = Instant::now();
    assert!(tiny.enqueue(sample, start));
    assert!(larger.enqueue(sample, start));
    tiny.take();
    larger.take();
    assert!(!tiny.enqueue(sample, start));
    assert!(!larger.enqueue(sample, start));
    assert!(tiny.enqueue(sample, start));
    assert!(!larger.enqueue(sample, start));
    tiny.take();
    let later = start + Duration::from_micros(500);
    assert!(tiny.enqueue(sample, later));
    assert!(!larger.enqueue(sample, later));
}
