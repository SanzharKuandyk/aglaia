//! A take follows the order of visible changes, including undo and redo.
//! Each patch is the inverse of one transition. Starting from the final
//! drawing, replay can walk back to the exact state where recording began.
use std::mem::size_of;

use crate::{
    document::{Document, LayerId},
    editor::Session,
};

use super::{Change, Replay};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingState {
    Off,
    Recording,
    Stopped,
    Full,
}

type Edit = (&'static str, Change);

#[derive(Default)]
pub(super) struct Recorder {
    edits: Vec<Edit>,
    bytes: usize,
    status: Status,
}

#[derive(Default)]
enum Status {
    #[default]
    Off,
    Live,
    Frozen {
        end: Box<Document>,
        full: bool,
    },
}

impl Recorder {
    pub(super) fn capture(
        &mut self,
        label: &'static str,
        change: &Change,
        doc: &Document,
        budget: usize,
    ) {
        if !matches!(self.status, Status::Live) {
            return;
        }

        // Include a base charge for controls such as visibility and opacity.
        // Tile charges are conservative because the history may share pixels.
        let cost = size_of::<Edit>() + change.bytes();
        if cost > budget.saturating_sub(self.bytes) {
            // The editor has already applied this edit. Reverse it only in
            // our snapshot so the final recorded frame still matches the log.
            let mut end = Box::new(doc.clone());
            let mut active = end.layers[0].id;
            change.clone().exchange(&mut end, &mut active);
            self.status = Status::Frozen { end, full: true };
            return;
        }
        self.bytes += cost;
        self.edits.push((label, change.clone()));
    }

    pub(super) fn replay(&self, doc: &Document, active: LayerId) -> Option<Replay> {
        let end = match &self.status {
            Status::Off => return None,
            Status::Live => doc,
            Status::Frozen { end, .. } => end.as_ref(),
        };
        Some(Replay {
            document: end.clone(),
            active,
            position: self.edits.len(),
            edits: self.edits.clone(),
        })
    }
}

impl Session {
    pub fn recording_state(&self) -> RecordingState {
        match self.history.recorder.status {
            Status::Off => RecordingState::Off,
            Status::Live => RecordingState::Recording,
            Status::Frozen { full: false, .. } => RecordingState::Stopped,
            Status::Frozen { full: true, .. } => RecordingState::Full,
        }
    }

    pub fn recorded_edits(&self) -> usize {
        self.history.recorder.edits.len()
    }

    pub fn start_recording(&mut self) {
        if self.drawing() || self.recording_state() != RecordingState::Off {
            return;
        }
        // An opacity drag may not merge across the recording boundary.
        self.history.seal();
        self.history.recorder.status = Status::Live;
    }

    pub fn stop_recording(&mut self) {
        if self.drawing() || self.recording_state() != RecordingState::Recording {
            return;
        }
        self.history.seal();
        self.history.recorder.status = Status::Frozen {
            end: Box::new(self.document.clone()),
            full: false,
        };
    }

    pub fn clear_recording(&mut self) {
        self.history.recorder = Recorder::default();
    }
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::Point;

    use crate::config::EditorConfig;

    use super::*;

    fn session() -> Session {
        let mut session = Session::new(Document::new("Take".into(), 256, 256).unwrap());
        session.configure(EditorConfig::parse("history_steps=2").unwrap());
        session
    }

    #[test]
    fn recording_keeps_evicted_strokes_and_abandoned_branches() {
        let mut s = session();
        let draw = |s: &mut Session, x| {
            s.begin(Point::new(x, 60.)).unwrap();
            s.finish();
        };
        draw(&mut s, 20.);
        s.start_recording();
        draw(&mut s, 60.);
        draw(&mut s, 100.);
        draw(&mut s, 140.);
        s.undo();
        s.redo();
        s.undo();
        draw(&mut s, 180.);
        assert_eq!(s.past().len(), 2);
        assert_eq!(s.future().len(), 0);
        assert_eq!(s.recorded_edits(), 7);
        s.stop_recording();
        draw(&mut s, 220.);
        let mut replay = s.replay();
        let ink = s.brush.ink;
        for (step, visible) in [
            (0, false),
            (3, true),
            (4, false),
            (5, true),
            (7, false),
            (0, false),
        ] {
            replay.seek(step);
            assert_eq!(replay.document.sample(140, 60) == ink, visible);
            assert_eq!(replay.document.sample(180, 60) == ink, step == 7);
            assert_eq!(replay.document.sample(20, 60), ink);
            assert_ne!(replay.document.sample(220, 60), ink);
        }
        s.clear_recording();
        assert_eq!(s.replay().len(), 2);
    }

    #[test]
    fn full_take_stops_before_overflow_and_survives_later_edits() {
        let mut s = session();
        s.history.policy.timelapse_bytes = size_of::<Edit>();
        s.start_recording();
        s.add_layer().unwrap();
        s.add_layer().unwrap();
        s.undo();
        s.undo();
        assert_eq!(s.recording_state(), RecordingState::Full);
        assert_eq!(s.document.layers.len(), 1);
        let mut replay = s.replay();
        assert_eq!(replay.len(), 1);
        assert_eq!(replay.document.layers.len(), 2);
        replay.seek(0);
        assert_eq!(replay.document.layers.len(), 1);
    }
}
