use std::time::{Duration, Instant};

use xilem::masonry::core::keyboard::{Code, Key, KeyState, KeyboardEvent, NamedKey};

use crate::workspace::Request;
use crate::{
    config::{Command, chord},
    editor::{FillMode, LassoFillMode, Tool},
};

use super::{App, Overlay, Page, root::AppEvents, widgets::PointerAreaAction};

const FOCUS_CLICK_GUARD: Duration = Duration::from_millis(150);

impl App {
    pub(super) fn canvas_pointer(&mut self, action: PointerAreaAction, practice: bool) {
        if matches!(
            action,
            PointerAreaAction::Pressed { .. } | PointerAreaAction::PanPressed { .. }
        ) && self
            .focus_regained
            .take()
            .is_some_and(|at| at.elapsed() <= FOCUS_CLICK_GUARD)
        {
            self.drawing_editor().suppress();
            return;
        }
        if matches!(
            action,
            PointerAreaAction::Pressed { .. }
                | PointerAreaAction::PanPressed { .. }
                | PointerAreaAction::TouchPressed { .. }
                | PointerAreaAction::EraserPressed { .. }
        ) && self.layer_ui.quick_actions_open
        {
            self.layer_ui.close_quick_actions();
            self.drawing_editor().suppress();
            return;
        }
        if let PointerAreaAction::Pressed { point, .. } = action {
            self.notice.clear();
            if practice
                && let Some(p) = self.training.practice.as_mut()
                && p.session.dismiss_peek()
            {
                p.bump_overlay();
            }
            if self.shortcuts.held.is_none() && std::mem::take(&mut self.layer_ui.picking_layer) {
                let editor = self.drawing_editor();
                let at = editor.canvas.document_point(point);
                self.notice = match editor.session.pick_layer(at) {
                    Ok(()) => editor.session.current_layer().name.clone(),
                    Err(error) => error.into(),
                };
                return;
            }
            if !self.active_editor().session.has_draft()
                && self.active_editor().tool() == Tool::Eraser
                && self.active_editor().session.current_layer().alpha_locked
            {
                self.notice = "Unlock transparency before erasing".into();
                return;
            }
            if !self.active_editor().session.has_draft()
                && self.active_editor().tool() == Tool::Fill
                && self.active_editor().session.fill_options.mode == FillMode::Bucket
            {
                if self.io.pending.is_some() {
                    self.notice = "Wait for save before filling".into();
                    return;
                }
                let editor = self.drawing_editor();
                let at = editor.canvas.document_point(point);
                if !editor.session.document.paint_bounds().contains(at) {
                    return;
                }
                let ink = editor.session.brush.ink;
                match editor.session.prepare_fill(at) {
                    Ok(job) => {
                        if !practice {
                            self.record_used_color([ink[0], ink[1], ink[2]]);
                        }
                        self.submit(Request::Fill(job));
                    }
                    Err(error) => self.notice = error.into(),
                }
                return;
            }
        }
        let stylus = self.pen.stylus;
        let secondary_ink = self.color.secondary;
        let shift = self.shortcuts.shift;
        let editor = self.drawing_editor();
        editor.session.secondary_ink = secondary_ink;
        editor.pinch_path = shift;
        let before = editor.session.revision();
        let lasso_fill =
            editor.tool() == Tool::Fill && editor.session.fill_options.mode == FillMode::Lasso;
        let lasso_cut = lasso_fill && editor.session.fill_options.lasso_mode == LassoFillMode::Cut;
        let marking = lasso_fill
            || matches!(
                editor.tool(),
                Tool::Brush | Tool::Eraser | Tool::Line | Tool::Rectangle | Tool::Ellipse
            );
        let result = editor.handle_with_stylus(action, stylus);
        let enclose = editor.pending_enclose.take();
        if let Err(error) = result {
            self.notice = error.into()
        } else if let Some(region) = enclose {
            if self.io.pending.is_some() {
                self.notice = "Wait for save before filling".into();
            } else {
                let editor = self.drawing_editor();
                let ink = editor.session.brush.ink;
                match editor.session.prepare_enclose_fill(region) {
                    Ok(job) => {
                        if !practice {
                            self.record_used_color([ink[0], ink[1], ink[2]]);
                        }
                        self.submit(Request::Fill(job));
                    }
                    Err(error) => self.notice = error.into(),
                }
            }
        } else if marking && self.drawing_editor().session.revision() != before {
            if !practice && self.editor.tool() != Tool::Eraser && !lasso_cut {
                let [r, g, b, _] = self.editor.session.brush.ink;
                self.record_used_color([r, g, b]);
            }
            if practice && let Some(p) = self.training.practice.as_mut() {
                p.marks = p.marks.saturating_add(1)
            }
            self.count_mark(practice)
        }
    }

    pub(super) fn event(&mut self, event: AppEvents) -> bool {
        self.mark_chrome_dirty();
        match event {
            AppEvents::FocusChanged(false) => {
                self.focus_regained = None;
                self.layer_ui.drag = None;
                self.layer_ui.last_click = None;
                self.layer_ui.close_blend();
                self.layer_ui.close_quick_actions();
                self.hint = None;
                self.brushes.size_preview = false;
                self.shortcuts.prefix.clear();
                self.layer_ui.picking_layer = false;
                self.shortcuts.held = None;
                self.shortcuts.shift = false;
                self.io.home_preview = false;
                self.collection.reset_view();
                self.brushes.test_pad.cancel();
                self.restore_pen_tool();
                self.color.drag = None;
                self.drawing_editor().pinch_path = false;
                self.drawing_editor().focus_lost();
                true
            }
            AppEvents::FocusChanged(true) => {
                self.focus_regained = Some(Instant::now());
                false
            }
            AppEvents::KeyboardEvent(e) => {
                let prev_shift = self.shortcuts.shift;
                if matches!(e.code, Code::ShiftLeft | Code::ShiftRight) {
                    self.shortcuts.shift = e.state == KeyState::Down;
                } else {
                    self.shortcuts.shift = e.modifiers.shift();
                }
                let handled = if e.state == KeyState::Down {
                    self.key(e)
                } else if self.shortcuts.held == Some(e.code) {
                    self.drawing_editor().release();
                    self.shortcuts.held = None;
                    true
                } else if matches!(e.code, Code::ControlLeft | Code::ControlRight)
                    && self.shortcuts.held == Some(Code::Space)
                    && self.drawing_editor().tool() == Tool::Zoom
                    && !self.drawing_editor().busy()
                {
                    // Releasing Ctrl while Space is still held drops HoldZoom back to HoldPan
                    // instead of leaving drag-zoom stuck until Space lifts.
                    self.drawing_editor().release();
                    self.drawing_editor().hold(Tool::Hand);
                    true
                } else {
                    false
                };
                handled || (prev_shift != self.shortcuts.shift && self.page == Page::Canvas)
            }
        }
    }

    fn key(&mut self, e: KeyboardEvent) -> bool {
        if e.is_composing {
            return false;
        }
        self.focus_regained = None;
        self.pen.cancel_tap();
        self.hint = None;
        if self.color.hex_edit.is_some() {
            if e.key == Key::Named(NamedKey::Escape) {
                self.color.hex_edit = None;
                self.color.hex_error = false;
                return true;
            }
            return false;
        }
        if self.layer_ui.quick_actions_open && e.key == Key::Named(NamedKey::Escape) {
            self.layer_ui.close_quick_actions();
            return true;
        }
        if self.layer_ui.blend_open && e.key == Key::Named(NamedKey::Escape) {
            self.layer_ui.close_blend();
            return true;
        }
        if self.layer_ui.brushes_open && e.key == Key::Named(NamedKey::Escape) {
            self.layer_ui.brushes_open = false;
            return true;
        }
        if self.layer_ui.drag.is_some() {
            if e.key == Key::Named(NamedKey::Enter)
                && matches!(self.overlay, Overlay::None)
                && self.drawing_editor().session.floating().is_some()
            {
                if let Err(error) = self.drawing_editor().commit_transform() {
                    self.notice = error.into();
                }
                return true;
            }
            if e.key == Key::Named(NamedKey::Escape) {
                self.layer_ui.drag = None;
            }
            return true;
        }
        if e.key == Key::Named(NamedKey::Enter) && matches!(self.overlay, Overlay::None) {
            if self.drawing_editor().session.liquify_draft().is_some() {
                self.drawing_editor().session.commit_liquify();
                return true;
            }
            if self.drawing_editor().session.finish_draft().is_some() {
                self.drawing_editor().session.commit_finish();
                return true;
            }
            if self.drawing_editor().session.floating().is_some() {
                if let Err(error) = self.drawing_editor().commit_transform() {
                    self.notice = error.into();
                }
                return true;
            }
        }
        if e.key == Key::Named(NamedKey::Escape) {
            if !self.shortcuts.prefix.is_empty() {
                self.shortcuts.prefix.clear();
                return true;
            }
            if self.io.pending == Some(Command::Library) {
                return false;
            }
            if self.io.destinations.folders.take().is_some() {
                return true;
            }
            if self.io.pending == Some(Command::Reference)
                && matches!(self.overlay, Overlay::Reference)
            {
                return false;
            }
            if self.io.pending == Some(Command::Training)
                && matches!(self.overlay, Overlay::SavePractice)
            {
                return false;
            }
            if self.shortcuts.held.take().is_some() {
                self.drawing_editor().release();
            }
            self.layer_ui.picking_layer = false;
            self.notice.clear();
            if let Overlay::Keys(keys) = &mut self.overlay
                && keys.back()
            {
                return true;
            }
            if matches!(self.overlay, Overlay::None)
                && !self.drawing_editor().busy()
                && self.drawing_editor().session.floating().is_none()
                && self.drawing_editor().session.finish_draft().is_none()
                && self.drawing_editor().session.liquify_draft().is_none()
            {
                if self.drawing_editor().session.selection.is_some() {
                    self.drawing_editor()
                        .session
                        .set_selection("Deselect", None);
                    return true;
                }
                if self.page == Page::Settings {
                    self.page = Page::Canvas;
                } else if self.page == Page::Cookbook {
                    self.brushes.test_pad.clear();
                    self.cookbook.clear_cache();
                    self.page = if self.previous_page == Page::Cookbook {
                        Page::Canvas
                    } else {
                        self.previous_page
                    };
                } else if self.viewport.focus_mode {
                    self.viewport.focus_mode = false
                } else if self.viewport.compact {
                    self.viewport.show_inspector = false
                }
            }
            self.brushes.test_pad.cancel();
            self.restore_pen_tool();
            self.overlay = Overlay::None;
            self.drawing_editor().cancel();
            return true;
        }
        match &self.overlay {
            Overlay::Keys(_) => {
                self.quick_key(e);
                true
            }
            Overlay::None => {
                // Pressing Ctrl while already holding Space upgrades HoldPan into HoldZoom.
                if !e.repeat
                    && matches!(e.code, Code::ControlLeft | Code::ControlRight)
                    && self.shortcuts.held == Some(Code::Space)
                    && self.drawing_editor().tool() == Tool::Hand
                    && !self.drawing_editor().busy()
                {
                    self.drawing_editor().release();
                    self.drawing_editor().hold(Tool::Zoom);
                    return true;
                }
                if self.mode_key(&e) {
                    return true;
                }
                let Some(key) = chord(&e) else { return false };
                if e.repeat && !self.shortcuts.prefix.is_empty() {
                    return false;
                }
                let pending = !self.shortcuts.prefix.is_empty();
                let sequence = if pending && key != "Ctrl+K" {
                    format!("{} {key}", self.shortcuts.prefix)
                } else {
                    key
                };
                self.shortcuts.prefix.clear();
                if let Some(command) = self.shortcuts.map.resolve(&sequence)
                    && (!e.repeat || matches!(command, Command::Smaller | Command::Larger))
                {
                    let held = match command {
                        Command::HoldRotate => Some(Tool::Rotate),
                        Command::HoldZoom => Some(Tool::Zoom),
                        Command::HoldPan => Some(Tool::Hand),
                        Command::HoldPick => Some(Tool::Picker),
                        _ => None,
                    };
                    if let Some(tool) = held {
                        if (self.page == Page::Canvas
                            || (self.page == Page::Training && self.training.practice.is_some()))
                            && !self.drawing_editor().busy()
                            && self.shortcuts.held.is_none()
                            && !self.pen.erasing()
                        {
                            self.drawing_editor().hold(tool);
                            self.shortcuts.held = Some(e.code)
                        }
                    } else {
                        self.dispatch(command);
                    }
                    true
                } else if !e.repeat && self.shortcuts.map.pending(&sequence) {
                    self.shortcuts.prefix = sequence;
                    true
                } else if !pending
                    && self.page == Page::Training
                    && self.training.practice.is_some()
                    && !e.repeat
                    && !e.modifiers.ctrl()
                    && !e.modifiers.alt()
                    && !e.modifiers.meta()
                {
                    // Fallback training shortcuts only when unbound in the user's keymap.
                    match &e.key {
                        Key::Named(NamedKey::Enter) => {
                            self.advance_practice();
                            true
                        }
                        Key::Character(ch) if ch.eq_ignore_ascii_case("n") => {
                            self.reroll_practice();
                            true
                        }
                        _ => false,
                    }
                } else {
                    pending
                }
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use xilem::kurbo::{Point, Size};
    use xilem::masonry::core::keyboard::{Code, Key, KeyboardEvent};

    use crate::brush::{Brush, Tip};

    use super::{App, AppEvents, Command, PointerAreaAction, Tool};

    #[test]
    fn eraser_clears_graphite_without_switching_recipe_or_interrupting_a_stroke() {
        let mut app = App::new();
        let graphite = Brush::default().preset(Tip::Pencil);
        app.editor.session.brush = graphite;
        app.editor.canvas.resize(Size::new(800., 600.));
        let point = Point::new(400., 300.);
        let at = app.editor.canvas.document_point(point);
        let alpha = |app: &App| {
            app.editor
                .session
                .current_layer()
                .pixel(at.x as i32, at.y as i32)
                .map_or(0, |pixel| pixel[3])
        };
        let erase = || {
            AppEvents::KeyboardEvent(KeyboardEvent::key_down(
                Key::Character("у".into()),
                Code::KeyE,
            ))
        };
        let paint = || {
            AppEvents::KeyboardEvent(KeyboardEvent::key_down(
                Key::Character("и".into()),
                Code::KeyB,
            ))
        };
        let press = PointerAreaAction::Pressed {
            point,
            pressure: 1.,
        };
        let release = PointerAreaAction::Released {
            point,
            pressure: 1.,
        };

        app.pointer(press);
        assert!(app.event(erase()));
        assert_eq!(app.editor.tool(), Tool::Brush);
        app.pointer(release);
        let painted = alpha(&app);
        assert!(painted > 0);
        assert_eq!(app.editor.session.past().next(), Some("Stroke"));

        assert!(app.event(erase()));
        assert_eq!(app.editor.tool(), Tool::Eraser);
        app.pointer(press);
        assert!(app.event(paint()));
        assert_eq!(app.editor.tool(), Tool::Eraser);
        app.pointer(release);
        assert_eq!(alpha(&app), 0);
        assert_eq!(app.editor.session.past().next(), Some("Erase"));
        assert!(app.event(paint()));
        assert_eq!(app.editor.tool(), Tool::Brush);
        assert_eq!(app.editor.session.brush, graphite);

        app.dispatch(Command::Undo);
        assert_eq!(alpha(&app), painted);
    }
}
