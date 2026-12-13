use xilem::masonry::core::keyboard::{Key, KeyState, KeyboardEvent, NamedKey};

use crate::workspace::Request;
use crate::{
    config::{Command, chord},
    editor::Tool,
};

use super::{App, Overlay, Page, root::AppEvents, widgets::PointerAreaAction};

impl App {
    pub(super) fn canvas_pointer(&mut self, action: PointerAreaAction, practice: bool) {
        if let PointerAreaAction::Pressed { point, .. } = action {
            self.notice.clear();
            if !practice && self.held_key.is_none() && std::mem::take(&mut self.picking_layer) {
                let at = self.editor.canvas.document_point(point);
                self.notice = match self.editor.session.pick_layer(at) {
                    Ok(()) => self.editor.session.current_layer().name.clone(),
                    Err(error) => error.into(),
                };
                return;
            }
            if !practice
                && self.editor.tool() == Tool::Eraser
                && self.editor.session.current_layer().alpha_locked
            {
                self.notice = "Unlock transparency before erasing".into();
                return;
            }
            if !practice && self.editor.tool() == Tool::Fill {
                if self.pending.is_some() {
                    self.notice = "Wait for save before filling".into();
                    return;
                }
                let at = self.editor.canvas.document_point(point);
                if !self.editor.session.document.paint_bounds().contains(at) {
                    return;
                }
                match self.editor.session.prepare_fill(at) {
                    Ok(job) => self.submit(Request::Fill(job)),
                    Err(error) => self.notice = error.into(),
                }
                return;
            }
        }
        let editor = self.drawing_editor();
        let before = editor.session.revision();
        let marking = matches!(
            editor.tool(),
            Tool::Brush | Tool::Eraser | Tool::Line | Tool::Rectangle | Tool::Ellipse
        );
        if let Err(error) = editor.handle(action) {
            self.notice = error.into()
        } else if marking && editor.session.revision() != before {
            if practice && let Some(p) = self.practice.as_mut() {
                p.marks = p.marks.saturating_add(1)
            }
            self.count_mark(practice)
        }
    }

    pub(super) fn event(&mut self, event: AppEvents) -> bool {
        match event {
            AppEvents::FocusChanged(false) => {
                self.leader = false;
                self.picking_layer = false;
                self.held_key = None;
                self.home_preview = false;
                self.test_pad.cancel();
                self.restore_pen_tool();
                self.color_drag = None;
                self.drawing_editor().cancel();
                true
            }
            AppEvents::KeyboardEvent(e) if e.state == KeyState::Down => self.key(e),
            AppEvents::KeyboardEvent(e) if self.held_key == Some(e.code) => {
                self.drawing_editor().release();
                self.held_key = None;
                true
            }
            _ => false,
        }
    }

    fn key(&mut self, e: KeyboardEvent) -> bool {
        if e.is_composing {
            return false;
        }
        self.pen.cancel_tap();
        if e.key == Key::Named(NamedKey::Escape) {
            if self.pending == Some(Command::Reference)
                && matches!(self.overlay, Overlay::Reference)
            {
                return false;
            }
            self.held_key = None;
            self.leader = false;
            self.picking_layer = false;
            self.notice.clear();
            if let Overlay::Keys(keys) = &mut self.overlay
                && keys.capture.take().is_some()
            {
                keys.leader = false;
                return true;
            }
            if matches!(self.overlay, Overlay::None) && !self.drawing_editor().busy() {
                if self.page == Page::Settings {
                    self.page = Page::Canvas;
                } else if self.focus_mode {
                    self.focus_mode = false
                } else if self.compact {
                    self.show_inspector = false
                }
            }
            self.test_pad.cancel();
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
                let was_leader = self.leader;
                if let Some(command) =
                    sequence(&e, &mut self.leader).and_then(|c| self.keys.resolve(&c))
                    && (!e.repeat || matches!(command, Command::Smaller | Command::Larger))
                {
                    let held = match command {
                        Command::HoldRotate => Some(Tool::Rotate),
                        Command::HoldPan => Some(Tool::Hand),
                        Command::HoldPick => Some(Tool::Picker),
                        _ => None,
                    };
                    if let Some(tool) = held {
                        if (self.page == Page::Canvas
                            || (self.page == Page::Training && self.practice.is_some()))
                            && !self.drawing_editor().busy()
                            && self.held_key.is_none()
                            && !self.pen.erasing()
                        {
                            self.drawing_editor().hold(tool);
                            self.held_key = Some(e.code)
                        }
                    } else {
                        self.dispatch(command);
                    }
                    true
                } else {
                    was_leader != self.leader
                }
            }
            _ => false,
        }
    }

    pub(super) fn capture(&mut self, command: Command) {
        if let Overlay::Keys(keys) = &mut self.overlay
            && command != Command::QuickKeys
        {
            keys.capture = Some(command);
            keys.leader = false;
            self.notice.clear();
        }
    }

    fn quick_key(&mut self, e: KeyboardEvent) {
        let Overlay::Keys(keys) = &mut self.overlay else {
            return;
        };
        if let Some(command) = keys.capture {
            if !e.repeat
                && let Some(key) = sequence(&e, &mut keys.leader)
            {
                match self.keys.rebind(command, key) {
                    Ok(()) => {
                        keys.capture = None;
                        self.notice = "Shortcut updated".into();
                        self.store_keys();
                    }
                    Err(msg) => self.notice = msg,
                }
            }
            return;
        }
        let len = self.keys.matches(&keys.query).count();
        match chord(&e).as_deref() {
            Some("Ctrl+J") => {
                keys.selected = (keys.selected + 1).min(len.saturating_sub(1));
                return;
            }
            Some("Ctrl+K") => {
                keys.selected = keys.selected.saturating_sub(1);
                return;
            }
            _ => {}
        }
        let selected = self
            .keys
            .matches(&keys.query)
            .nth(keys.selected)
            .map(|b| b.command);
        match &e.key {
            Key::Named(NamedKey::ArrowDown) => {
                keys.selected = (keys.selected + 1).min(len.saturating_sub(1))
            }
            Key::Named(NamedKey::ArrowUp) => keys.selected = keys.selected.saturating_sub(1),
            Key::Named(NamedKey::Backspace) => {
                keys.query.pop();
                keys.selected = 0
            }
            Key::Named(NamedKey::F2) => {
                if let Some(cmd) = selected {
                    self.capture(cmd)
                }
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(cmd) = selected {
                    self.run_key(cmd)
                }
            }
            Key::Character(s)
                if !e.modifiers.ctrl() && !e.modifiers.alt() && keys.query.len() < 32 =>
            {
                keys.query.push_str(s);
                keys.selected = 0;
            }
            _ => {}
        }
    }

    pub(super) fn run_key(&mut self, command: Command) {
        self.overlay = Overlay::None;
        self.dispatch(command);
    }
}

fn sequence(e: &KeyboardEvent, leader: &mut bool) -> Option<String> {
    let key = chord(e)?;
    if key == "," {
        *leader = true;
        return None;
    }
    if std::mem::take(leader) {
        Some(format!(", {key}"))
    } else {
        Some(key)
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
