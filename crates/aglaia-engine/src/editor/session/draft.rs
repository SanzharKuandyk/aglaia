//! Shared live-draft lifecycle and bounded undo/redo history.
//!
//! Every interactive canvas mode (Transform, Finish, Liquify) implements
//! `DraftMode` and stores its own reversible steps in `DraftHistory`, so
//! `Ctrl+Z`, `Ctrl+Y`, and `Reset` work consistently inside every mode without
//! discarding in-progress work or ejecting the artist back to another tool.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::{
    document::{Document, LayerId},
    editor::Selection,
};

use super::{FinishDraft, FloatingSelection, History, LiquifyDraft, prefs::ToolPrefs};

const DEFAULT_DRAFT_STEPS: usize = 64;

/// A single self-inverting edit inside a live draft mode.
/// Applying `exchange` swaps the stored inverse with the draft's live state so
/// undo and redo share one path.
pub(super) trait DraftStep<Target> {
    fn exchange(&mut self, target: &mut Target);
}

/// Bounded undo/redo stack reusable across any interactive draft mode.
pub(super) struct DraftHistory<S> {
    undo: VecDeque<S>,
    redo: VecDeque<S>,
    limit: usize,
    last_merge: Option<(u8, Instant)>,
}

impl<S> Default for DraftHistory<S> {
    fn default() -> Self {
        Self::new(DEFAULT_DRAFT_STEPS)
    }
}

impl<S> DraftHistory<S> {
    pub fn new(limit: usize) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            limit: limit.max(1),
            last_merge: None,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn seal(&mut self) {
        self.last_merge = None;
    }

    /// Record a discrete reversible step (stroke, drag, flip, preset, reset).
    pub fn record(&mut self, step: S) {
        self.redo.clear();
        self.seal();
        self.undo.push_back(step);
        while self.undo.len() > self.limit {
            self.undo.pop_front();
        }
    }

    /// Record a continuous edit (slider scrub or repeated arrow nudge).
    /// Rapid updates sharing `merge_key` within `window` keep the original
    /// pre-burst inverse on top of `undo` so one `Ctrl+Z` reverts the burst.
    pub fn record_merged(&mut self, step: S, merge_key: u8, window: Duration) {
        self.redo.clear();
        let now = Instant::now();
        let merged = !window.is_zero()
            && !self.undo.is_empty()
            && self
                .last_merge
                .is_some_and(|(key, at)| key == merge_key && now.duration_since(at) < window);
        self.last_merge = Some((merge_key, now));
        if merged {
            return;
        }
        self.undo.push_back(step);
        while self.undo.len() > self.limit {
            self.undo.pop_front();
        }
    }

    pub fn undo<T>(&mut self, target: &mut T) -> bool
    where
        S: DraftStep<T>,
    {
        self.seal();
        let Some(mut step) = self.undo.pop_back() else {
            return false;
        };
        step.exchange(target);
        self.redo.push_back(step);
        true
    }

    pub fn redo<T>(&mut self, target: &mut T) -> bool
    where
        S: DraftStep<T>,
    {
        self.seal();
        let Some(mut step) = self.redo.pop_back() else {
            return false;
        };
        step.exchange(target);
        self.undo.push_back(step);
        true
    }
}

/// Uniform boundary implemented by every live interactive canvas draft.
pub(super) trait DraftMode {
    fn is_modified(&self) -> bool;

    fn can_undo(&self) -> bool;

    fn can_redo(&self) -> bool;

    fn undo(&mut self, doc: &mut Document) -> bool;

    fn redo(&mut self, doc: &mut Document) -> bool;

    fn reset(&mut self, doc: &mut Document);

    fn sync_prefs(&self, prefs: &mut ToolPrefs);

    fn cancel(self, doc: &mut Document, active: &mut LayerId, selection: &mut Option<Selection>);

    fn commit(
        self,
        doc: &mut Document,
        active: &mut LayerId,
        history: &mut History,
        selection: &mut Option<Selection>,
    ) -> Result<(), &'static str>;
}

/// Mutually exclusive live canvas draft owned by `Session`.
pub(super) enum ActiveDraft {
    Transform(FloatingSelection),
    Finish(FinishDraft),
    Liquify(LiquifyDraft),
}

impl ActiveDraft {
    pub fn is_modified(&self) -> bool {
        match self {
            Self::Transform(d) => d.is_modified(),
            Self::Finish(d) => d.is_modified(),
            Self::Liquify(d) => d.is_modified(),
        }
    }

    pub fn can_undo(&self) -> bool {
        match self {
            Self::Transform(d) => d.can_undo(),
            Self::Finish(d) => d.can_undo(),
            Self::Liquify(d) => d.can_undo(),
        }
    }

    pub fn can_redo(&self) -> bool {
        match self {
            Self::Transform(d) => d.can_redo(),
            Self::Finish(d) => d.can_redo(),
            Self::Liquify(d) => d.can_redo(),
        }
    }

    pub fn undo(&mut self, doc: &mut Document) -> bool {
        match self {
            Self::Transform(d) => d.undo(doc),
            Self::Finish(d) => d.undo(doc),
            Self::Liquify(d) => d.undo(doc),
        }
    }

    pub fn redo(&mut self, doc: &mut Document) -> bool {
        match self {
            Self::Transform(d) => d.redo(doc),
            Self::Finish(d) => d.redo(doc),
            Self::Liquify(d) => d.redo(doc),
        }
    }

    pub fn sync_prefs(&self, prefs: &mut ToolPrefs) {
        match self {
            Self::Transform(d) => d.sync_prefs(prefs),
            Self::Finish(d) => d.sync_prefs(prefs),
            Self::Liquify(d) => d.sync_prefs(prefs),
        }
    }

    pub fn cancel(
        self,
        doc: &mut Document,
        active: &mut LayerId,
        selection: &mut Option<Selection>,
    ) {
        match self {
            Self::Transform(d) => d.cancel(doc, active, selection),
            Self::Finish(d) => d.cancel(doc, active, selection),
            Self::Liquify(d) => d.cancel(doc, active, selection),
        }
    }

    pub fn commit(
        self,
        doc: &mut Document,
        active: &mut LayerId,
        history: &mut History,
        selection: &mut Option<Selection>,
    ) -> Result<(), &'static str> {
        match self {
            Self::Transform(d) => d.commit(doc, active, history, selection),
            Self::Finish(d) => d.commit(doc, active, history, selection),
            Self::Liquify(d) => d.commit(doc, active, history, selection),
        }
    }
}
