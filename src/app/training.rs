//! A practice sheet owns its own document, camera and undo stack.
//! Only an explicit save creates a file. The project target is never reused.
use crate::{brush::Tip, editor::Tool};

use super::{App, Command, Document, EditorScreen, Location, Overlay, Page, Request, SaveMode};

pub(super) struct Lesson {
    pub title: &'static str,
    pub summary: &'static str,
    pub tasks: [&'static str; 3],
    pub tip: Tip,
}

pub(super) const LESSONS: [Lesson; 3] = [
    Lesson {
        title: "Line confidence",
        summary: "Arcs, spacing and taper",
        tip: Tip::Nib,
        tasks: [
            "Draw five long C curves from your shoulder.",
            "Draw five S curves with even spacing.",
            "Taper the ends of three paired curves.",
        ],
    },
    Lesson {
        title: "Hair rhythm",
        summary: "Silhouettes, locks and strands",
        tip: Tip::Rake,
        tasks: [
            "Block in one sweeping hair silhouette.",
            "Split it into three overlapping locks.",
            "Add a few loose strands against the flow.",
        ],
    },
    Lesson {
        title: "Light & shadow",
        summary: "Form, cast shadow and rim",
        tip: Tip::Pencil,
        tasks: [
            "Sketch a sphere and mark a light direction.",
            "Shade the far side and cast a shadow.",
            "Lift a thin rim with the eraser.",
        ],
    },
];

pub(super) struct Practice {
    pub lesson: &'static Lesson,
    pub editor: EditorScreen,
    pub task: usize,
    pub marks: u32,
    pub task_start: u32,
    pub name: String,
    pub saved: Option<u64>,
}

impl Practice {
    pub fn new(lesson: &'static Lesson) -> Self {
        let doc = Document::new(lesson.title.into(), 1600, 1136).expect("practice preset");
        let mut editor = EditorScreen::new(doc);
        editor.session.brush = editor.session.brush.preset(lesson.tip);
        Self {
            lesson,
            editor,
            task: 0,
            marks: 0,
            task_start: 0,
            name: lesson.title.into(),
            saved: None,
        }
    }
    pub fn unsaved(&self) -> bool {
        self.marks > 0 && self.saved != Some(self.editor.session.revision())
    }
}

impl App {
    pub(super) fn drawing_editor(&mut self) -> &mut EditorScreen {
        if self.page == Page::Training
            && let Some(sheet) = &mut self.practice
        {
            return &mut sheet.editor;
        }
        &mut self.editor
    }
    pub(super) fn training_command(&mut self, command: Command) {
        use Command::*;
        let Some(p) = self.practice.as_mut() else {
            return;
        };
        let s = &mut p.editor.session;
        match command {
            Brush => s.tool = Tool::Brush,
            Eraser => s.tool = Tool::Eraser,
            Hand => s.tool = Tool::Hand,
            Stabilize => {
                s.brush.cycle_stabilization();
                self.notice = s.brush.stabilization_label();
            }
            Smaller => s.brush.diameter = s.brush.diameter.saturating_sub(2).max(1),
            Larger => s.brush.diameter = (s.brush.diameter + 2).min(128),
            Fit => p.editor.canvas.fit(),
            Undo | Redo => p.editor.travel(command == Redo, 1),
            Save if self.pending.is_none() => self.overlay = Overlay::SavePractice,
            _ => self.notice = "Switch to Canvas for this command".into(),
        }
    }
    pub(super) fn next_task(&mut self) {
        let Some(p) = &mut self.practice else { return };
        if p.editor.busy() {
            return;
        }
        if p.task_start == p.marks {
            self.notice = "Make a mark before continuing".into();
            return;
        }
        self.notice.clear();
        if p.task + 1 == p.lesson.tasks.len() {
            self.overlay = Overlay::ReviewPractice;
            self.flush_activity(false);
        } else {
            p.task += 1;
            p.task_start = p.marks;
        }
    }
    pub(super) fn save_practice(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let Some(sheet) = &mut self.practice else {
            return;
        };
        let location = match Location::named("Training", &sheet.name, true, false) {
            Ok(l) => l,
            Err(e) => {
                self.notice = e.into();
                return;
            }
        };
        let mut doc = sheet.editor.session.snapshot();
        doc.name = sheet.name.trim().into();
        let revision = sheet.editor.session.revision();
        self.submit(Request::Save {
            location,
            doc,
            revision,
            mode: SaveMode::Create,
        });
        if self.pending == Some(Command::Save) {
            self.pending = Some(Command::Training)
        }
    }
}
