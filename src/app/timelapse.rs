//! The transport addresses frames, independent of how they are produced.
//! A skipped edit still changes later frames. It only loses its screen time.
use crate::editor::Replay;

use super::{App, Overlay, screens::CanvasView};

pub(super) struct Timeline {
    pub frame: usize,
    pub start: Option<usize>,
    pub playing: bool,
    skipped: Vec<bool>,
}

impl Timeline {
    fn new(last: usize) -> Self {
        Self {
            frame: last,
            start: None,
            playing: false,
            skipped: vec![false; last + 1],
        }
    }

    pub fn last(&self) -> usize {
        self.skipped.len() - 1
    }

    pub fn skipped(&self) -> usize {
        self.skipped.iter().filter(|&&cut| cut).count()
    }

    pub fn cut(&mut self) {
        self.playing = false;
        if let Some(first) = self.start.take() {
            let (a, b) = (first.min(self.frame), first.max(self.frame));
            self.skipped[a..=b].fill(true);
        } else {
            self.start = Some(self.frame);
        }
    }

    pub fn reset(&mut self) {
        self.skipped.fill(false);
        self.start = None;
    }

    fn next(&self, from: usize) -> Option<usize> {
        (from..=self.last()).find(|&i| !self.skipped[i])
    }
}

pub(super) struct Preview {
    pub timeline: Timeline,
    pub replay: Replay,
    pub canvas: CanvasView,
}

impl Preview {
    pub fn seek(&mut self, frame: usize) {
        self.timeline.frame = frame.min(self.timeline.last());
        self.replay.seek(self.timeline.frame);
        self.canvas.page = self.replay.document.frame_rect();
    }

    pub fn play_pause(&mut self) {
        if self.timeline.playing {
            self.timeline.playing = false;
            return;
        }
        let start = self.timeline.frame;
        let first = if self.timeline.next(start + 1).is_none() {
            0
        } else {
            start
        };
        if let Some(frame) = self.timeline.next(first) {
            self.seek(frame);
            self.timeline.playing = true;
        }
    }

    pub fn tick(&mut self) {
        if !self.timeline.playing {
            return;
        }
        if let Some(frame) = self.timeline.next(self.timeline.frame + 1) {
            self.seek(frame);
        } else {
            self.timeline.playing = false;
        }
    }
}

impl App {
    pub(super) fn show_replay(&mut self) {
        let replay = self.active_editor().session.replay();
        self.overlay = Overlay::Timelapse(Box::new(Preview {
            timeline: Timeline::new(replay.len()),
            canvas: CanvasView::new(&replay.document),
            replay,
        }));
    }

    pub(super) fn with_preview(&mut self, f: impl FnOnce(&mut Preview)) {
        if let Overlay::Timelapse(preview) = &mut self.overlay {
            f(preview);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Command;

    #[test]
    fn skip_changes_exposure_without_dropping_edits_or_touching_live_history() {
        let mut app = App::new();
        for _ in 0..4 {
            app.dispatch(Command::NewLayer);
        }
        let revision = app.editor.session.revision();
        app.show_replay();
        let Overlay::Timelapse(p) = &mut app.overlay else {
            panic!()
        };
        p.seek(3);
        p.timeline.cut();
        p.seek(1);
        p.timeline.cut();
        p.seek(0);
        assert_eq!(p.replay.document.layers.len(), 1);
        p.play_pause();
        p.tick();
        assert_eq!(p.timeline.frame, 4);
        assert_eq!(p.replay.document.layers.len(), 5);
        p.tick();
        assert!(!p.timeline.playing);
        p.timeline.reset();
        p.play_pause();
        p.tick();
        assert_eq!(p.timeline.frame, 1);
        assert_eq!(app.editor.session.revision(), revision);
        assert_eq!(app.editor.session.past().len(), 4);
        assert_eq!(app.editor.session.document.layers.len(), 5);
    }
}
