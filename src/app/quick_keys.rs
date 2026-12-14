//! Quick keys owns its draft. Browsing and recording never dispatch a canvas
//! command until the user explicitly runs it or saves a binding.
use xilem::masonry::core::keyboard::{Key, KeyboardEvent, NamedKey};

use crate::config::{Binding, Command, Group, Keymap, MAX_CHORDS, MAX_STEPS, chord};

use super::{App, Overlay};

#[derive(Default)]
pub(super) struct QuickKeys {
    pub group: Group,
    pub query: String,
    pub selected: usize,
    pub capture: Option<Recording>,
    pub draft: Option<MacroDraft>,
    pub picking: bool,
}

pub(super) struct Recording {
    pub command: Command,
    pub keys: Vec<String>,
}

#[derive(Default)]
pub(super) struct MacroDraft {
    pub editing: Option<Command>,
    pub name: String,
    pub steps: Vec<Command>,
    pub deleting: bool,
}

impl QuickKeys {
    pub fn back(&mut self) -> bool {
        if self.capture.take().is_some() {
            return true;
        }
        if self.picking {
            self.picking = false;
            self.filter(Group::Macros);
        } else if let Some(draft) = &mut self.draft
            && draft.deleting
        {
            draft.deleting = false;
        } else if self.draft.take().is_some() {
            self.filter(Group::Macros);
        } else {
            return false;
        }
        true
    }

    pub fn filter(&mut self, group: Group) {
        self.query.clear();
        self.selected = 0;
        self.group = group;
    }

    pub fn matches<'a>(&self, map: &'a Keymap) -> impl Iterator<Item = &'a Binding> + use<'a> {
        map.matches(&self.query, self.group, self.picking)
    }

    pub fn rows(short: bool) -> usize {
        if short { 6 } else { 9 }
    }
}

impl App {
    pub(super) fn edit_keys(&mut self, edit: impl FnOnce(&mut QuickKeys)) {
        if let Overlay::Keys(state) = &mut self.overlay {
            self.notice.clear();
            edit(state);
        }
    }

    pub(super) fn capture(&mut self, command: Command) {
        if command != Command::QuickKeys {
            self.edit_keys(|state| {
                state.capture = Some(Recording {
                    command,
                    keys: Vec::new(),
                })
            });
        }
    }

    pub(super) fn assign_keys(&mut self, value: Option<String>) {
        let Overlay::Keys(state) = &mut self.overlay else {
            return;
        };
        let Some(recording) = &state.capture else {
            return;
        };
        if value.is_none() && recording.keys.is_empty() {
            self.notice = "Press a key first or choose Unbind".into();
            return;
        }
        let key = value.unwrap_or_else(|| recording.keys.join(" "));
        match self.shortcuts.map.rebind(recording.command, key) {
            Err(message) => self.notice = message,
            Ok(()) => {
                let command = recording.command;
                state.capture = None;
                state.query.clear();
                state.selected = self
                    .shortcuts
                    .map
                    .matches("", state.group, false)
                    .position(|b| b.command == command)
                    .unwrap_or_default();
                self.notice = "Shortcut updated".into();
                self.store_keys();
            }
        }
    }

    pub(super) fn open_macro(&mut self, command: Option<Command>) {
        let draft = command
            .map(|cmd| {
                let binding = self.shortcuts.map.binding(cmd);
                MacroDraft {
                    editing: Some(cmd),
                    name: binding.label.clone(),
                    steps: binding.steps.clone(),
                    deleting: false,
                }
            })
            .unwrap_or_default();
        self.edit_keys(|s| s.draft = Some(draft));
    }

    pub(super) fn edit_macro(&mut self, edit: impl FnOnce(&mut MacroDraft)) {
        self.edit_keys(|s| {
            if let Some(d) = &mut s.draft {
                edit(d)
            }
        });
    }

    pub(super) fn save_macro(&mut self) {
        let Overlay::Keys(state) = &mut self.overlay else {
            return;
        };
        let Some(draft) = &state.draft else { return };
        if draft.deleting
            && let Some(cmd) = draft.editing
        {
            self.shortcuts.map.remove_macro(cmd);
            state.draft = None;
            state.filter(Group::Macros);
            self.store_keys();
            return;
        }
        let new = draft.editing.is_none();
        match self
            .shortcuts
            .map
            .save_macro(draft.editing, &draft.name, &draft.steps)
        {
            Err(message) => self.notice = message,
            Ok(cmd) => {
                state.back();
                state.selected = state
                    .matches(&self.shortcuts.map)
                    .position(|b| b.command == cmd)
                    .unwrap_or_default();
                if new {
                    self.capture(cmd);
                }
                self.notice = "Macro saved".into();
                self.store_keys();
            }
        }
    }

    pub(super) fn run_key(&mut self, command: Command) {
        if let Overlay::Keys(state) = &mut self.overlay
            && state.picking
        {
            if let Some(draft) = &mut state.draft
                && draft.steps.len() < MAX_STEPS
            {
                draft.steps.push(command);
            }
            state.back();
            self.notice.clear();
            return;
        }
        self.overlay = Overlay::None;
        self.dispatch(command);
    }

    pub(super) fn move_key(&mut self, delta: isize) {
        if let Overlay::Keys(state) = &mut self.overlay {
            let last = state.matches(&self.shortcuts.map).count().saturating_sub(1);
            state.selected = state.selected.saturating_add_signed(delta).min(last);
        }
    }

    pub(super) fn quick_key(&mut self, e: KeyboardEvent) {
        let Overlay::Keys(state) = &mut self.overlay else {
            return;
        };
        if let Some(recording) = &mut state.capture {
            if e.repeat {
                return;
            }
            if e.key == Key::Named(NamedKey::Enter) {
                self.assign_keys(None);
            } else if let Some(key) = chord(&e) {
                self.notice.clear();
                if recording.keys.len() == MAX_CHORDS {
                    self.notice = format!("Up to {MAX_CHORDS} keys in sequence");
                } else {
                    recording.keys.push(key);
                }
            }
            return;
        }
        if state.draft.is_some() && !state.picking {
            return;
        }
        let selected = state
            .matches(&self.shortcuts.map)
            .nth(state.selected)
            .map(|b| b.command);
        let page = QuickKeys::rows(self.viewport.short) as isize;
        match chord(&e).as_deref() {
            Some("Ctrl+J" | "ArrowDown") => return self.move_key(1),
            Some("Ctrl+K" | "ArrowUp") => return self.move_key(-1),
            Some("PageDown") => return self.move_key(page),
            Some("PageUp") => return self.move_key(-page),
            _ => {}
        }
        self.notice.clear();
        match &e.key {
            Key::Named(NamedKey::Backspace) => {
                state.query.pop();
                state.selected = 0
            }
            Key::Named(NamedKey::F2) if !state.picking => {
                if let Some(cmd) = selected {
                    self.capture(cmd)
                }
            }
            Key::Named(NamedKey::Enter) if !e.repeat => {
                if let Some(cmd) = selected {
                    self.run_key(cmd)
                }
            }
            Key::Character(s)
                if !e.modifiers.ctrl() && !e.modifiers.alt() && state.query.len() < 40 =>
            {
                state.query.push_str(s);
                state.selected = 0;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use xilem::masonry::core::keyboard::Code;

    use crate::app::root::AppEvents;
    use crate::config::Command::{Opacity, Preset, ShadowLayer};

    use super::*;

    fn press(app: &mut App, key: Key) {
        app.event(AppEvents::KeyboardEvent(KeyboardEvent::key_down(
            key,
            Code::Unidentified,
        )));
    }

    #[test]
    fn a_macro_records_without_drawing_then_runs_once_after_the_final_chord() {
        let mut app = App::new();
        app.dispatch(Command::QuickKeys);
        app.open_macro(None);
        app.edit_macro(|d| d.name = "Shading".into());
        for cmd in [Command::MarkReference, ShadowLayer, Preset(0), Opacity(35)] {
            app.edit_keys(|s| s.picking = true);
            app.run_key(cmd);
        }
        app.save_macro();
        for c in ["j", "j", "s"] {
            press(&mut app, Key::Character(c.into()))
        }
        press(&mut app, Key::Named(NamedKey::Enter));
        press(&mut app, Key::Named(NamedKey::Escape));
        assert_eq!(app.editor.session.document.layers.len(), 1);
        press(&mut app, Key::Character("j".into()));
        press(&mut app, Key::Named(NamedKey::Escape));
        assert!(app.shortcuts.prefix.is_empty());
        for c in ["j", "j"] {
            press(&mut app, Key::Character(c.into()))
        }
        assert_eq!(app.editor.session.document.layers.len(), 1);
        press(&mut app, Key::Character("s".into()));
        assert_eq!(app.editor.session.document.layers.len(), 2);
        assert!(app.editor.session.document.layers[0].fill_reference);
        assert_eq!(app.editor.session.brush.opacity, 35);
        assert!(app.shortcuts.prefix.is_empty());
    }
}
