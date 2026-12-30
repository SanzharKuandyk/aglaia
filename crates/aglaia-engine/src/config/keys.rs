//! A chord is one key with modifiers. A sequence joins chords with spaces.
//! A macro stores command identities so rebinding a key cannot change its steps.
use std::collections::BTreeSet;

use crate::brush::Shelf;

use super::{
    Command::{self, *},
    DEFAULTS,
};

pub const MAX_CHORDS: usize = 4;
pub const MAX_STEPS: usize = 8;
const MAX_MACROS: u8 = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    All,
    Tools,
    Brushes,
    Layers,
    View,
    Other,
    Macros,
}

impl Group {
    pub const TABS: [(Self, &'static str); 7] = [
        (Self::All, "All"),
        (Self::Tools, "Tools"),
        (Self::Brushes, "Brushes"),
        (Self::Layers, "Layers"),
        (Self::View, "View"),
        (Self::Other, "Other"),
        (Self::Macros, "Macros"),
    ];
}

impl Command {
    pub fn group(self) -> Group {
        match self {
            Macro(_) => Group::Macros,
            Preset(_) | Brushes | Studio | PreviousBrush | ResetSize | Smaller | Larger
            | Opacity(_) | Smoothing(_) | Stabilize => Group::Brushes,
            PasteLayer | Rasterize | NewLayer | NewFolder | VectorLayer | ShadowLayer
            | LightLayer | Up | Down | LayerAbove | LayerBelow | LayerMenu | Visibility
            | Rename | Duplicate | Delete | LockLayer | AlphaLock | ClipLayer | CycleBlend
            | PickLayer | Finish | SelectOpaque | LayersOnly | MarkReference => Group::Layers,
            Panel | Layouts | Focus | Fit | Mirror | Straighten | ZoomIn | ZoomOut | Dock
            | Rotate | HoldZoom | HoldPan | HoldRotate | Hand | PasteReference | Reference
            | ToggleReference | ValueCheck | QuickActions | Cookbook | Palette => Group::View,
            Brush | Eraser | Fill | Picker | HoldPick | Lasso | Select | Transform | Liquify
            | Object | Line | Rectangle | Ellipse | StylePath | SmoothPath | ThickenPath
            | ThinPath | Deselect | Clear | FillSource | Colors | Swap | Swatch(_) => Group::Tools,
            _ => Group::Other,
        }
    }

    // Each step must finish synchronously without opening a window, waiting
    // for a pointer release or starting another macro.
    pub fn macro_step(self) -> bool {
        matches!(
            self,
            Brush
                | Eraser
                | Fill
                | Picker
                | Lasso
                | Select
                | Object
                | Line
                | Rectangle
                | Ellipse
                | Deselect
                | FillSource
                | Swap
                | Swatch(_)
                | Preset(_)
                | Opacity(_)
                | Smoothing(_)
                | Smaller
                | Larger
                | ResetSize
                | NewLayer
                | NewFolder
                | ShadowLayer
                | LightLayer
                | VectorLayer
                | Duplicate
                | CycleBlend
                | ClipLayer
                | ValueCheck
                | Visibility
                | LockLayer
                | MarkReference
                | LayerAbove
                | LayerBelow
                | Fit
                | Hand
                | Mirror
                | Straighten
                | ZoomIn
                | ZoomOut
                | Focus
                | Panel
                | LayersOnly
        )
    }
}

#[derive(Debug, Clone)]
pub struct Binding {
    pub command: Command,
    pub label: String,
    pub chord: String,
    pub steps: Vec<Command>,
    id: String,
    pub default: &'static str,
}

impl Binding {
    fn new(command: Command, label: String, default: &'static str) -> Self {
        // Presets may move in the catalog. Persist their names, never indices.
        let id = match command {
            Preset(_) => format!("Brush/{label}"),
            _ => format!("{command:?}"),
        };
        Self {
            command,
            label,
            chord: default.into(),
            steps: Vec::new(),
            id,
            default,
        }
    }
}

#[derive(Debug)]
pub struct Keymap(Vec<Binding>);

impl Default for Keymap {
    fn default() -> Self {
        let mut rows: Vec<_> = DEFAULTS
            .iter()
            .map(|&(cmd, name, key)| Binding::new(cmd, name.into(), key))
            .collect();
        for (i, recipe) in Shelf::default().entries().iter().enumerate() {
            rows.push(Binding::new(Preset(i), recipe.name.clone(), ""));
        }
        for i in 0..7 {
            rows.push(Binding::new(Swatch(i), format!("Use swatch {}", i + 1), ""));
        }
        for n in [10, 25, 35, 50, 75, 100] {
            rows.push(Binding::new(Opacity(n), format!("Brush opacity {n}%"), ""));
        }
        for n in [0, 35, 65, 90] {
            rows.push(Binding::new(
                Smoothing(n),
                format!("Stroke smoothing {n}%"),
                "",
            ));
        }
        Self(rows)
    }
}

fn prefix(short: &str, long: &str) -> bool {
    long.strip_prefix(short)
        .is_some_and(|tail| tail.starts_with(' '))
}

fn valid_sequence(key: &str) -> bool {
    key.split(' ').count() <= MAX_CHORDS
        && key.split(' ').all(|chord| {
            if matches!(chord, "Ctrl+K" | "Ctrl+W" | "Ctrl+Q" | "Alt+Tab") {
                return false;
            }
            let mut base = chord;
            for modifier in ["Ctrl+", "Alt+", "Shift+"] {
                base = base.strip_prefix(modifier).unwrap_or(base);
            }
            (base.len() == 1
                && base.as_bytes()[0].is_ascii_graphic()
                && !base.as_bytes()[0].is_ascii_lowercase())
                || matches!(
                    base,
                    "Space"
                        | "Backspace"
                        | "Delete"
                        | "Tab"
                        | "Home"
                        | "End"
                        | "PageUp"
                        | "PageDown"
                        | "ArrowUp"
                        | "ArrowDown"
                        | "ArrowLeft"
                        | "ArrowRight"
                        | "Insert"
                )
                || base.strip_prefix('F').is_some_and(|n| {
                    n.parse::<u8>()
                        .is_ok_and(|i| (1..=24).contains(&i) && i.to_string() == n)
                })
        })
}

impl Keymap {
    pub fn binding(&self, c: Command) -> &Binding {
        self.0
            .iter()
            .find(|b| b.command == c)
            .expect("registered command")
    }

    pub fn resolve(&self, key: &str) -> Option<Command> {
        self.0
            .iter()
            .find(|b| !key.is_empty() && b.chord == key)
            .map(|b| b.command)
    }

    pub fn pending(&self, key: &str) -> bool {
        self.0.iter().any(|b| prefix(key, &b.chord))
    }

    pub fn matches<'a>(
        &'a self,
        query: &str,
        group: Group,
        steps_only: bool,
    ) -> impl Iterator<Item = &'a Binding> + use<'a> {
        let query = query.to_lowercase();
        self.0.iter().filter(move |b| {
            (group == Group::All || b.command.group() == group)
                && (!steps_only || b.command.macro_step())
                && (query.is_empty()
                    || b.label.to_lowercase().contains(&query)
                    || b.chord.to_lowercase().contains(&query))
        })
    }

    fn conflict(&self, cmd: Command, key: &str) -> Option<&Binding> {
        self.0.iter().find(|b| {
            b.command != cmd
                && !key.is_empty()
                && !b.chord.is_empty()
                && (b.chord == key || prefix(key, &b.chord) || prefix(&b.chord, key))
        })
    }

    pub fn rebind(&mut self, command: Command, key: String) -> Result<(), String> {
        if command == QuickKeys || (!key.is_empty() && !valid_sequence(&key)) {
            return Err("Reserved or unsupported shortcut".into());
        }
        if let Some(b) = self.conflict(command, &key) {
            return Err(format!("Conflicts with {} ({})", b.label, b.chord));
        }
        let row = self
            .0
            .iter_mut()
            .find(|b| b.command == command)
            .ok_or("Unknown command")?;
        row.chord = key;
        Ok(())
    }

    pub fn save_macro(
        &mut self,
        editing: Option<Command>,
        name: &str,
        steps: &[Command],
    ) -> Result<Command, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 28 || name.chars().any(char::is_control) {
            return Err("Use a name of 1–28 characters".into());
        }
        if self
            .0
            .iter()
            .any(|b| Some(b.command) != editing && b.label.eq_ignore_ascii_case(name))
        {
            return Err("Choose a distinct macro name".into());
        }
        if steps.is_empty()
            || steps.len() > MAX_STEPS
            || steps
                .iter()
                .any(|s| !s.macro_step() || !self.0.iter().any(|b| b.command == *s))
        {
            return Err(format!("Choose 1–{MAX_STEPS} editor commands"));
        }
        let cmd = match editing {
            Some(Macro(i)) if i < MAX_MACROS => Macro(i),
            Some(_) => return Err("Invalid macro".into()),
            None => (0..MAX_MACROS)
                .map(Macro)
                .find(|c| !self.0.iter().any(|b| b.command == *c))
                .ok_or("Macro library is full")?,
        };
        if let Some(row) = self.0.iter_mut().find(|b| b.command == cmd) {
            row.label = name.into();
            row.steps = steps.to_vec();
        } else {
            let mut row = Binding::new(cmd, name.into(), "");
            row.steps = steps.to_vec();
            self.0.push(row);
        }
        Ok(cmd)
    }

    pub fn remove_macro(&mut self, cmd: Command) {
        if matches!(cmd, Macro(_)) {
            self.0.retain(|b| b.command != cmd);
        }
    }

    pub fn encode(&self) -> String {
        let mut text = String::new();
        for b in &self.0 {
            if b.default.is_empty() && b.chord.is_empty() && b.steps.is_empty() {
                continue;
            }
            text.push_str(&format!("{}={}", b.id, b.chord));
            if !b.steps.is_empty() {
                text.push('\t');
                text.push_str(&b.label);
                for &step in &b.steps {
                    text.push('\t');
                    text.push_str(&self.binding(step).id);
                }
            }
            text.push('\n');
        }
        text
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut map = Self::default();
        let mut seen = BTreeSet::new();
        for line in text.lines() {
            let (id, data) = line.split_once('=')?;
            if !seen.insert(id) {
                return None;
            }
            let mut fields = data.split('\t');
            let key = fields.next()?;
            if let Some(slot) = id.strip_prefix("Macro(").and_then(|s| s.strip_suffix(')')) {
                let cmd = Macro(slot.parse().ok()?);
                if format!("{cmd:?}") != id {
                    return None;
                }
                let name = fields.next()?;
                let steps = fields
                    .map(|s| map.0.iter().find(|b| b.id == s).map(|b| b.command))
                    .collect::<Option<Vec<_>>>()?;
                map.save_macro(Some(cmd), name, &steps).ok()?;
            } else if fields.next().is_some() {
                return None;
            }
            let b = map.0.iter_mut().find(|b| b.id == id)?;
            if b.command == QuickKeys {
                if key != b.default {
                    return None;
                }
            } else if !key.is_empty() && key != "Alt" && !valid_sequence(key) {
                return None;
            }
            b.chord = key.into();
        }
        // Profiles from older versions take priority over newly added defaults.
        for &(cmd, _, default) in DEFAULTS {
            let b = map.binding(cmd);
            if b.chord == "Alt"
                || (!seen.contains(b.id.as_str())
                    && !default.is_empty()
                    && map.conflict(cmd, default).is_some())
            {
                let key = std::iter::once(default.to_owned())
                    .chain(('A'..='Z').map(|c| format!(", {c}")))
                    .find(|s| map.conflict(cmd, s).is_none())
                    .unwrap_or_default();
                map.0.iter_mut().find(|row| row.command == cmd)?.chord = key;
            }
        }
        map.0
            .iter()
            .all(|b| map.conflict(b.command, &b.chord).is_none())
            .then_some(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longer_sequences_cannot_shadow_existing_keys_in_either_direction() {
        let mut keys = Keymap::default();
        assert!(keys.rebind(Brush, "E S".into()).is_err());
        keys.rebind(Brush, "J J Shift+S".into()).unwrap();
        assert!(keys.rebind(Eraser, "J".into()).is_err());
        assert!(keys.rebind(Eraser, "J J Shift+S".into()).is_err());
        keys.rebind(Eraser, "J J E".into()).unwrap();
        assert!(keys.pending("J J"));
        assert!(!keys.pending("J J E"));
        assert!(keys.rebind(Brush, "Ctrl+K J".into()).is_err());
        assert!(keys.rebind(Brush, "J J E J J".into()).is_err());
        assert!(keys.rebind(QuickKeys, String::new()).is_err());
    }

    #[test]
    fn saved_macros_use_stable_brush_names_and_keep_unbound_commands() {
        let mut keys = Keymap::default();
        let steps = [ShadowLayer, Preset(0), Opacity(35)];
        let cmd = keys.save_macro(None, "Shadow = pencil", &steps).unwrap();
        keys.rebind(cmd, "J F6 Ctrl+Shift+S".into()).unwrap();
        keys.rebind(Brush, String::new()).unwrap();
        keys.rebind(Preset(0), "B".into()).unwrap();
        let saved = keys.encode();
        assert!(saved.contains("Brush/Pencil"));
        let mut loaded = Keymap::decode(&saved).unwrap();
        assert_eq!(loaded.resolve("B"), Some(Preset(0)));
        assert_eq!(loaded.binding(cmd).steps, steps);
        assert_eq!(loaded.encode(), saved);
        assert!(loaded.save_macro(Some(cmd), "Recursive", &[cmd]).is_err());
        assert!(loaded.save_macro(None, "Save files", &[Save]).is_err());
        loaded.remove_macro(cmd);
        assert!(loaded.resolve("J F6 Ctrl+Shift+S").is_none());
        assert!(Keymap::decode(&loaded.encode()).is_some());
    }
}
