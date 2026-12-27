//! Shared drill session state: deterministic RNG, study/draw/compare phase
//! state machine, sprint tracking and overlay preferences.

use std::time::{SystemTime, UNIX_EPOCH};

/// Lightweight deterministic PRNG so every drill seed reproduces identically
/// across platforms and unit tests without an external dependency.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0.0, 1.0)`.
    pub(crate) fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    pub(crate) fn range(&mut self, min: f64, max: f64) -> f64 {
        min + (max - min) * self.f64()
    }

    pub(crate) fn usize(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }

    pub(crate) fn chance(&mut self, probability: f64) -> bool {
        self.f64() < probability
    }

    pub(crate) fn sign(&mut self) -> f64 {
        if self.next_u64() & 1 == 0 { 1.0 } else { -1.0 }
    }
}

pub(crate) fn fresh_seed(salt: u64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x1234_5678_9ABC_DEF0, |d| d.as_nanos() as u64);
    let mut rng = Rng::new(nanos ^ salt.wrapping_mul(0x517C_C1B7_2722_0A95));
    rng.next_u64() & 0xFFFF_FFFF
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrillMode {
    Copy,
    Flash,
    Solve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrillPhase {
    Study { remaining_ms: u32 },
    Draw { remaining_ms: Option<u32> },
    Compare,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompareMode {
    Hidden,
    SideBySide,
    GhostOverlay,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CompareOptions {
    pub mode: CompareMode,
    pub opacity: f32,
    pub show_construction: bool,
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self {
            mode: CompareMode::Hidden,
            opacity: 0.48,
            show_construction: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefPlacement {
    Sidebar,
    OnCanvas,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoundAdvance {
    PhaseChanged,
    NextRound,
    SprintComplete,
}

pub(crate) const DRAW_PRESETS_SECS: [u16; 4] = [0, 30, 60, 120];
pub(crate) const SPRINT_PRESETS: [Option<u8>; 4] = [None, Some(3), Some(5), Some(10)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DrillSession {
    pub seed: u64,
    pub mode: DrillMode,
    pub study_secs: u16,
    pub draw_secs: u16,
    pub phase: DrillPhase,
    pub paused: bool,
    pub peek: bool,
    pub placement: RefPlacement,
    pub compare: CompareOptions,
    pub preferred_compare: CompareMode,
    pub sprint_total: Option<u8>,
    pub round: u16,
    pub completed_rounds: u16,
}

impl DrillSession {
    pub(crate) fn new(
        seed: u64,
        mode: DrillMode,
        placement: RefPlacement,
        draw_secs: u16,
        sprint_total: Option<u8>,
    ) -> Self {
        let study_secs = if mode == DrillMode::Flash { 10 } else { 0 };
        let preferred_compare = CompareMode::GhostOverlay;
        let mut session = Self {
            seed,
            mode,
            study_secs,
            draw_secs,
            phase: DrillPhase::Draw { remaining_ms: None },
            paused: true,
            peek: false,
            placement,
            compare: CompareOptions::default(),
            preferred_compare,
            sprint_total,
            round: 1,
            completed_rounds: 0,
        };
        session.begin_phase(false);
        session
    }

    /// Initialize the starting phase for a round. When `auto_start` is `false`
    /// (mode switch, settings edit, or fresh drill), timed phases start armed
    /// and paused so the artist decides when the clock starts.
    pub(crate) fn begin_phase(&mut self, auto_start: bool) {
        self.peek = false;
        self.compare.mode = CompareMode::Hidden;
        self.phase = if self.mode == DrillMode::Flash && self.study_secs > 0 {
            DrillPhase::Study {
                remaining_ms: u32::from(self.study_secs) * 1000,
            }
        } else {
            DrillPhase::Draw {
                remaining_ms: (self.draw_secs > 0).then(|| u32::from(self.draw_secs) * 1000),
            }
        };
        self.paused = !auto_start && self.is_timed();
    }

    pub(crate) fn is_timed(&self) -> bool {
        matches!(
            self.phase,
            DrillPhase::Study { .. }
                | DrillPhase::Draw {
                    remaining_ms: Some(_)
                }
        )
    }

    /// True when a timed phase has not started counting down yet.
    pub(crate) fn is_armed(&self) -> bool {
        if !self.paused {
            return false;
        }
        match self.phase {
            DrillPhase::Study { remaining_ms } => remaining_ms == u32::from(self.study_secs) * 1000,
            DrillPhase::Draw {
                remaining_ms: Some(ms),
            } => ms == u32::from(self.draw_secs) * 1000,
            _ => false,
        }
    }

    pub(crate) fn set_mode(&mut self, mode: DrillMode) {
        if self.mode == mode {
            return;
        }
        if mode == DrillMode::Flash && self.study_secs == 0 {
            self.study_secs = 10;
        }
        self.mode = mode;
        // Never start counting down automatically on a mode switch.
        self.begin_phase(false);
    }

    pub(crate) fn set_study_secs(&mut self, secs: u16) {
        self.study_secs = secs;
        if self.mode == DrillMode::Flash {
            self.begin_phase(false);
        }
    }

    pub(crate) fn set_draw_secs(&mut self, secs: u16) {
        self.draw_secs = secs;
        self.begin_phase(false);
    }

    pub(crate) fn reset_timer(&mut self) {
        self.begin_phase(false);
    }

    /// True while the artist is actively peeking at a hidden Memory reference.
    pub(crate) fn is_peeking(&self) -> bool {
        self.mode == DrillMode::Flash
            && self.peek
            && matches!(self.phase, DrillPhase::Draw { .. })
            && self.compare.mode == CompareMode::Hidden
    }

    /// Hide a temporary Memory peek once the artist resumes drawing.
    pub(crate) fn dismiss_peek(&mut self) -> bool {
        if self.peek {
            self.peek = false;
            true
        } else {
            false
        }
    }

    pub(crate) fn set_sprint_total(&mut self, total: Option<u8>) {
        self.sprint_total = total;
        if let Some(limit) = total
            && self.round > u16::from(limit)
        {
            self.round = u16::from(limit);
        }
    }

    pub(crate) fn reroll(&mut self, next_seed: u64) {
        let was_running = self.is_ticking();
        self.seed = next_seed;
        self.begin_phase(was_running);
    }

    pub(crate) fn is_ticking(&self) -> bool {
        !self.paused
            && matches!(
                self.phase,
                DrillPhase::Study { .. }
                    | DrillPhase::Draw {
                        remaining_ms: Some(_)
                    }
            )
    }

    pub(crate) fn show_reference(&self) -> bool {
        match self.mode {
            DrillMode::Copy => true,
            DrillMode::Flash => {
                matches!(self.phase, DrillPhase::Study { .. } | DrillPhase::Compare)
                    || self.peek
                    || self.compare.mode != CompareMode::Hidden
            }
            DrillMode::Solve => {
                self.phase == DrillPhase::Compare || self.compare.mode != CompareMode::Hidden
            }
        }
    }

    pub(crate) fn show_solution(&self) -> bool {
        self.compare.mode != CompareMode::Hidden || self.phase == DrillPhase::Compare
    }

    pub(crate) fn toggle_compare(&mut self) {
        if matches!(self.phase, DrillPhase::Study { .. }) {
            // In Study phase, skip straight to Draw instead of jumping into Compare
            // before the artist has made a single mark.
            self.skip_study();
            return;
        }
        if self.show_solution() {
            self.compare.mode = CompareMode::Hidden;
            self.peek = false;
            if self.phase == DrillPhase::Compare {
                self.phase = DrillPhase::Draw {
                    remaining_ms: (self.draw_secs > 0).then(|| u32::from(self.draw_secs) * 1000),
                };
                self.paused = true;
            }
        } else {
            self.peek = false;
            self.compare.mode = self.preferred_compare;
            self.phase = DrillPhase::Compare;
            self.paused = true;
        }
    }

    pub(crate) fn set_compare_mode(&mut self, mode: CompareMode) {
        if mode != CompareMode::Hidden {
            self.preferred_compare = mode;
            self.compare.mode = mode;
            self.phase = DrillPhase::Compare;
            self.paused = true;
        } else {
            self.compare.mode = CompareMode::Hidden;
        }
    }

    pub(crate) fn toggle_pause(&mut self) {
        if matches!(
            self.phase,
            DrillPhase::Study { .. }
                | DrillPhase::Draw {
                    remaining_ms: Some(_)
                }
        ) {
            self.paused = !self.paused;
        }
    }

    pub(crate) fn skip_study(&mut self) {
        if matches!(self.phase, DrillPhase::Study { .. }) {
            self.phase = DrillPhase::Draw {
                remaining_ms: (self.draw_secs > 0).then(|| u32::from(self.draw_secs) * 1000),
            };
            self.peek = false;
        }
    }

    /// Advance along the natural `Study -> Draw -> NextRound` loop.
    pub(crate) fn advance(&mut self) -> RoundAdvance {
        if matches!(self.phase, DrillPhase::Study { .. }) {
            self.skip_study();
            return RoundAdvance::PhaseChanged;
        }
        self.next_round()
    }

    pub(crate) fn next_round(&mut self) -> RoundAdvance {
        if let Some(total) = self.sprint_total
            && self.round >= u16::from(total)
        {
            self.completed_rounds = self.completed_rounds.max(self.round).min(u16::from(total));
            return RoundAdvance::SprintComplete;
        }
        self.completed_rounds = self.completed_rounds.saturating_add(1);
        self.round = self.round.saturating_add(1);
        RoundAdvance::NextRound
    }

    /// Step active countdown by `delta_ms`. Returns `true` if visible state changed.
    pub(crate) fn tick_ms(&mut self, delta_ms: u32) -> bool {
        if !self.is_ticking() {
            return false;
        }
        match &mut self.phase {
            DrillPhase::Study { remaining_ms } => {
                let prev_sec = remaining_ms.div_ceil(1000);
                *remaining_ms = remaining_ms.saturating_sub(delta_ms);
                if *remaining_ms == 0 {
                    self.skip_study();
                    true
                } else {
                    remaining_ms.div_ceil(1000) != prev_sec
                }
            }
            DrillPhase::Draw {
                remaining_ms: Some(rem),
            } => {
                let prev_sec = rem.div_ceil(1000);
                *rem = rem.saturating_sub(delta_ms);
                if *rem == 0 {
                    self.compare.mode = self.preferred_compare;
                    self.phase = DrillPhase::Compare;
                    self.paused = true;
                    true
                } else {
                    rem.div_ceil(1000) != prev_sec
                }
            }
            _ => false,
        }
    }

    pub(crate) fn remaining_secs(&self) -> Option<u32> {
        match self.phase {
            DrillPhase::Study { remaining_ms } => Some(remaining_ms.div_ceil(1000)),
            DrillPhase::Draw {
                remaining_ms: Some(ms),
            } => Some(ms.div_ceil(1000)),
            _ => None,
        }
    }

    pub(crate) fn urgent_timer(&self) -> bool {
        !self.paused && self.remaining_secs().is_some_and(|s| s > 0 && s <= 5)
    }

    pub(crate) fn formatted_time(&self) -> String {
        let secs = self.remaining_secs().unwrap_or(0);
        format!("{}:{:02}", secs / 60, secs % 60)
    }

    pub(crate) fn seed_hex(&self) -> String {
        format!("{:08X}", self.seed & 0xFFFF_FFFF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_per_seed() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..32 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn flash_session_transitions_study_draw_compare() {
        let mut s = DrillSession::new(7, DrillMode::Flash, RefPlacement::Sidebar, 30, Some(2));
        s.set_study_secs(5);
        // Mode / timer setup arms the clock without auto-starting it.
        assert!(matches!(s.phase, DrillPhase::Study { remaining_ms: 5000 }));
        assert!(s.is_armed());
        assert!(!s.is_ticking());
        assert!(s.show_reference());
        assert!(!s.show_solution());

        s.toggle_pause();
        assert!(s.is_ticking());
        assert!(s.tick_ms(5000));
        assert!(matches!(
            s.phase,
            DrillPhase::Draw {
                remaining_ms: Some(30_000)
            }
        ));
        assert!(!s.show_reference());
        assert!(!s.show_solution());

        assert!(s.tick_ms(30_000));
        assert_eq!(s.phase, DrillPhase::Compare);
        assert!(s.show_solution());
        assert!(!s.is_ticking());

        assert_eq!(s.next_round(), RoundAdvance::NextRound);
        assert_eq!(s.round, 2);
        assert_eq!(s.next_round(), RoundAdvance::SprintComplete);
    }
}
