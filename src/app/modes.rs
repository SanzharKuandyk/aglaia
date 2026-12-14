//! Mode-scoped single-key shortcuts for temporary canvas modes (Transform,
//! Finish, and Selection while Select/Lasso is active).
//!
//! Uses physical key codes with no Ctrl/Alt/Meta modifiers so bindings stay
//! layout-independent (e.g. Cyrillic/Kazakh layouts) without shadowing global
//! chords such as Ctrl+Z, Ctrl+Space, or Space pan.

use xilem::{
    kurbo::Vec2,
    masonry::core::keyboard::{Code, KeyboardEvent},
};

use crate::{
    config::Command,
    editor::{FinishDraft, FinishMode, Tool},
};

use super::{App, Overlay, Page};

impl App {
    pub(super) fn mode_key(&mut self, event: &KeyboardEvent) -> bool {
        if self.page != Page::Canvas
            || !matches!(self.overlay, Overlay::None)
            || !self.shortcuts.prefix.is_empty()
            || self.shortcuts.held.is_some()
            || self.drawing_editor().busy()
            || self.pen.erasing()
            || self.document_pending()
            || event.modifiers.ctrl()
            || event.modifiers.alt()
            || event.modifiers.meta()
        {
            return false;
        }

        if self.editor.session.floating().is_some() {
            return self.transform_mode_key(event);
        }
        if self.editor.session.finish_draft().is_some() {
            return self.finish_mode_key(event);
        }
        if self.editor.session.selection.is_some()
            && matches!(self.editor.tool(), Tool::Select | Tool::Lasso)
        {
            return self.selection_mode_key(event);
        }
        false
    }

    fn transform_mode_key(&mut self, event: &KeyboardEvent) -> bool {
        let step = if event.modifiers.shift() { 10. } else { 1. };
        let nudge = match event.code {
            Code::ArrowLeft => Some(Vec2::new(-step, 0.)),
            Code::ArrowRight => Some(Vec2::new(step, 0.)),
            Code::ArrowUp => Some(Vec2::new(0., -step)),
            Code::ArrowDown => Some(Vec2::new(0., step)),
            _ => None,
        };
        if let Some(delta) = nudge {
            self.editor.session.nudge_floating(delta);
            return true;
        }
        if event.repeat || event.modifiers.shift() {
            return false;
        }
        match event.code {
            Code::KeyA => {
                if let Err(error) = self.editor.session.commit_transform() {
                    self.notice = error.into();
                }
                true
            }
            Code::KeyH => {
                self.editor.session.flip_floating(true);
                true
            }
            Code::KeyV => {
                self.editor.session.flip_floating(false);
                true
            }
            Code::KeyR => {
                self.editor.session.reset_floating();
                true
            }
            _ => false,
        }
    }

    fn finish_mode_key(&mut self, event: &KeyboardEvent) -> bool {
        if event.repeat || event.modifiers.shift() {
            return false;
        }
        match event.code {
            Code::KeyA => {
                self.editor.session.commit_finish();
                true
            }
            Code::KeyR => {
                self.editor.session.update_finish(FinishDraft::reset_active);
                true
            }
            Code::Digit1 => {
                self.editor
                    .session
                    .update_finish(|d| d.mode = FinishMode::Color);
                true
            }
            Code::Digit2 => {
                self.editor
                    .session
                    .update_finish(|d| d.mode = FinishMode::Curve);
                true
            }
            Code::Digit3 => {
                self.editor
                    .session
                    .update_finish(|d| d.mode = FinishMode::Blur);
                true
            }
            Code::Digit4 => {
                self.editor
                    .session
                    .update_finish(|d| d.mode = FinishMode::Gradient);
                true
            }
            _ => false,
        }
    }

    fn selection_mode_key(&mut self, event: &KeyboardEvent) -> bool {
        if event.repeat || event.modifiers.shift() {
            return false;
        }
        match event.code {
            Code::KeyT => {
                self.dispatch(Command::Transform);
                true
            }
            Code::KeyD => {
                self.dispatch(Command::Deselect);
                true
            }
            _ => false,
        }
    }
}
