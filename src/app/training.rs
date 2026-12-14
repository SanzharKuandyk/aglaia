//! A practice sheet owns its own document, camera and undo stack.
//! Only an explicit save creates a file. The project target is never reused.

use std::sync::LazyLock;

use crate::{brush::Tip, editor::Tool};

use super::{App, Command, Document, EditorScreen, Location, Overlay, Page, Request, SaveMode};

pub(super) struct Lesson {
    pub title: &'static str,
    pub summary: &'static str,
    pub tasks: Box<[&'static str]>,
    pub tip: Tip,
}

impl Lesson {
    // These are bundled resources. Read once on first opening Training.
    // Keep the chosen brush independent of the language of the exercise.
    fn bundled(tip: Tip, text: &'static str) -> Self {
        let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let title = lines.next().expect("lesson title");
        let summary = lines.next().expect("lesson summary");
        let tasks: Box<[_]> = lines.collect();
        assert!(!tasks.is_empty(), "missing tasks in {title}");
        Self {
            title,
            summary,
            tasks,
            tip,
        }
    }
}

pub(super) static LESSONS: LazyLock<[Lesson; 3]> = LazyLock::new(|| {
    [
        Lesson::bundled(
            Tip::Nib,
            include_str!("../../resources/en/lessons/line-confidence.txt"),
        ),
        Lesson::bundled(
            Tip::Rake,
            include_str!("../../resources/en/lessons/hair-rhythm.txt"),
        ),
        Lesson::bundled(
            Tip::Pencil,
            include_str!("../../resources/en/lessons/light-shadow.txt"),
        ),
    ]
});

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

    pub fn on_last_task(&self) -> bool {
        self.task + 1 == self.lesson.tasks.len()
    }

    pub fn unsaved(&self) -> bool {
        self.marks > 0 && self.saved != Some(self.editor.session.revision())
    }
}

#[test]
fn each_bundled_lesson_can_start_and_finish() {
    for lesson in LESSONS.iter() {
        let mut sheet = Practice::new(lesson);
        assert!(!lesson.summary.is_empty());
        assert!(!sheet.on_last_task());
        sheet.task = lesson.tasks.len() - 1;
        assert!(sheet.on_last_task());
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
            Smaller | Larger => s.step_tool_diameter(command == Larger),
            Fit => p.editor.canvas.fit(),
            Undo | Redo => p.editor.travel(command == Redo, 1),
            Save if self.io.pending.is_none() => self.overlay = Overlay::SavePractice,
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
        if p.on_last_task() {
            self.overlay = Overlay::ReviewPractice;
            self.flush_activity(false);
        } else {
            p.task += 1;
            p.task_start = p.marks;
        }
    }

    pub(super) fn save_practice(&mut self) {
        if self.io.pending.is_some() {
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
        if self.io.pending == Some(Command::Save) {
            self.io.pending = Some(Command::Training)
        }
    }
}
