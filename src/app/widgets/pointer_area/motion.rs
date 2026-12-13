//! Limit how often high-rate input asks Xilem to rebuild. Each packet keeps
//! its samples in order, including pressure changes at the same position.
use std::time::{Duration, Instant};

use xilem::masonry::core::EventCtx;

use crate::config::{Desktop, Profile};

use super::{PointerAreaAction, PointerPacket};

// Masonry delivers animation actions after presentation. Also flush during
// sustained input so the displayed stroke stays close to the cursor.
const INTERVAL: Duration = Desktop::MOTION_INTERVAL;
const CAPACITY: usize = Desktop::MOTION_CAPACITY;

#[derive(Default)]
pub(super) struct Motion {
    pending: Vec<PointerAreaAction>,
    last_send: Option<Instant>,
}

impl Motion {
    pub(super) fn push(&mut self, ctx: &mut EventCtx<'_>, sample: PointerAreaAction) {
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
                .is_none_or(|t| now.duration_since(t) >= INTERVAL)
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
        match self.pending.len() {
            0 => None,
            1 => self.pending.pop().map(PointerPacket::Single),
            _ => Some(PointerPacket::Motion(std::mem::take(&mut self.pending))),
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
    assert!(matches!(motion.take(), Some(PointerPacket::Single(_))));
    assert!(!motion.enqueue(sample(0.9), start));
    assert!(!motion.enqueue(sample(0.3), start));
    assert!(motion.enqueue(sample(0.6), start + INTERVAL));
    let Some(PointerPacket::Motion(packet)) = motion.take() else {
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
    for n in 1..=CAPACITY {
        assert_eq!(motion.enqueue(sample(0.5), start + INTERVAL), n == CAPACITY);
    }
}
