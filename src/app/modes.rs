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
    editor::{FinishMode, LiquifyMode, Tool, TransformMode},
};

use super::{App, Overlay};

impl App {
    pub(super) fn mode_key(&mut self, event: &KeyboardEvent) -> bool {
        if !self.is_drawing_surface()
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

        if self.active_editor().session.liquify_draft().is_some() {
            return self.liquify_mode_key(event);
        }
        if self.active_editor().session.floating().is_some() {
            return self.transform_mode_key(event);
        }
        if self.active_editor().session.finish_draft().is_some() {
            return self.finish_mode_key(event);
        }
        if self.active_editor().session.selection.is_some()
            && matches!(self.active_editor().tool(), Tool::Select | Tool::Lasso)
        {
            return self.selection_mode_key(event);
        }
        false
    }

    fn liquify_mode_key(&mut self, event: &KeyboardEvent) -> bool {
        if event.repeat || event.modifiers.shift() {
            return false;
        }
        match event.code {
            Code::KeyA => {
                self.drawing_editor().session.commit_liquify();
                true
            }
            Code::KeyQ => {
                self.drawing_editor().session.cancel_liquify();
                true
            }
            Code::KeyR => {
                self.drawing_editor().session.reset_liquify();
                true
            }
            Code::KeyL => {
                if let Some(next) = self
                    .active_editor()
                    .session
                    .liquify_draft()
                    .map(|d| d.scope.next())
                    && let Err(error) = self.drawing_editor().session.set_liquify_scope(next)
                {
                    self.notice = error.into();
                }
                true
            }
            Code::Digit1 => {
                let s = &mut self.drawing_editor().session;
                if let Some(d) = s.liquify_draft_mut() {
                    d.mode = LiquifyMode::Push;
                    s.tool_prefs.liquify.mode = LiquifyMode::Push;
                }
                true
            }
            Code::Digit2 => {
                let s = &mut self.drawing_editor().session;
                if let Some(d) = s.liquify_draft_mut() {
                    d.mode = LiquifyMode::Pinch;
                    s.tool_prefs.liquify.mode = LiquifyMode::Pinch;
                }
                true
            }
            Code::Digit3 => {
                let s = &mut self.drawing_editor().session;
                if let Some(d) = s.liquify_draft_mut() {
                    d.mode = LiquifyMode::Expand;
                    s.tool_prefs.liquify.mode = LiquifyMode::Expand;
                }
                true
            }
            Code::Digit4 => {
                let s = &mut self.drawing_editor().session;
                if let Some(d) = s.liquify_draft_mut() {
                    d.mode = LiquifyMode::Twirl;
                    s.tool_prefs.liquify.mode = LiquifyMode::Twirl;
                }
                true
            }
            Code::Digit5 => {
                let s = &mut self.drawing_editor().session;
                if let Some(d) = s.liquify_draft_mut() {
                    d.mode = LiquifyMode::Reconstruct;
                    s.tool_prefs.liquify.mode = LiquifyMode::Reconstruct;
                }
                true
            }
            _ => false,
        }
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
            self.drawing_editor().session.nudge_floating(delta);
            return true;
        }
        if event.repeat || event.modifiers.shift() {
            return false;
        }
        match event.code {
            Code::KeyT
                if self
                    .active_editor()
                    .session
                    .floating()
                    .is_some_and(|f| f.mode == TransformMode::Move) =>
            {
                if let Err(error) = self.drawing_editor().session.begin_transform() {
                    self.notice = error.into();
                }
                true
            }
            Code::KeyA => {
                if let Err(error) = self.drawing_editor().commit_transform() {
                    self.notice = error.into();
                }
                true
            }
            Code::KeyQ | Code::KeyX => {
                self.drawing_editor().session.cancel_transform();
                true
            }
            Code::KeyH => {
                self.drawing_editor().session.flip_floating(true);
                true
            }
            Code::KeyV => {
                self.drawing_editor().session.flip_floating(false);
                true
            }
            Code::KeyR => {
                self.drawing_editor().session.reset_floating();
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
                self.drawing_editor().session.commit_finish();
                true
            }
            Code::KeyQ => {
                self.drawing_editor().session.cancel_finish();
                true
            }
            Code::KeyR => {
                self.drawing_editor().session.reset_finish();
                true
            }
            Code::Digit1 => {
                self.drawing_editor()
                    .session
                    .update_finish(|d| d.mode = FinishMode::Color);
                true
            }
            Code::Digit2 => {
                self.drawing_editor()
                    .session
                    .update_finish(|d| d.mode = FinishMode::Curve);
                true
            }
            Code::Digit3 => {
                self.drawing_editor()
                    .session
                    .update_finish(|d| d.mode = FinishMode::Blur);
                true
            }
            Code::Digit4 => {
                self.drawing_editor()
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

#[cfg(test)]
mod tests {
    use xilem::{
        kurbo::Point,
        masonry::core::keyboard::{
            Code, Key, KeyState, KeyboardEvent, Location, Modifiers, NamedKey,
        },
    };

    use crate::{app::App, config::Command, editor::Tool};

    fn press(code: Code) -> KeyboardEvent {
        KeyboardEvent {
            state: KeyState::Down,
            key: Key::Named(NamedKey::Unidentified),
            code,
            location: Location::Standard,
            modifiers: Modifiers::default(),
            repeat: false,
            is_composing: false,
        }
    }

    #[test]
    fn left_hand_cancel_and_tool_switch_exit_modes_without_reaching_for_esc() {
        let mut app = App::new();
        app.editor.session.begin(Point::new(100., 100.)).unwrap();
        app.editor.session.finish();

        // Transform cancels cleanly on Q or X.
        app.editor.session.begin_transform().unwrap();
        assert!(app.mode_key(&press(Code::KeyQ)));
        assert!(app.editor.session.floating().is_none());

        app.editor.session.begin_transform().unwrap();
        assert!(app.mode_key(&press(Code::KeyX)));
        assert!(app.editor.session.floating().is_none());

        // Switching to Brush auto-commits Transform instead of trapping the artist.
        app.editor.session.begin_transform().unwrap();
        app.editor
            .session
            .floating_mut()
            .unwrap()
            .image
            .placement
            .center
            .x += 40.;
        app.dispatch(Command::Brush);
        assert!(app.editor.session.floating().is_none());
        assert_eq!(app.editor.session.tool, Tool::Brush);

        // Liquify cancels cleanly on Q; untouched Liquify exits when switching to Eraser.
        app.dispatch(Command::Liquify);
        assert!(app.editor.session.liquify_draft().is_some());
        assert!(app.mode_key(&press(Code::KeyQ)));
        assert!(app.editor.session.liquify_draft().is_none());

        app.dispatch(Command::Liquify);
        assert!(app.editor.session.liquify_draft().is_some());
        app.dispatch(Command::Eraser);
        assert!(app.editor.session.liquify_draft().is_none());
        assert_eq!(app.editor.session.tool, Tool::Eraser);

        // Finish cancels cleanly on Q.
        app.dispatch(Command::Finish);
        assert!(app.editor.session.finish_draft().is_some());
        assert!(app.mode_key(&press(Code::KeyQ)));
        assert!(app.editor.session.finish_draft().is_none());
    }
}
