use std::collections::BTreeSet;

use xilem::masonry::core::keyboard::{Code, Key, KeyboardEvent, NamedKey};

#[cfg(test)]
mod compile;
mod editor;
mod settings;

pub use editor::EditorConfig;
pub(crate) use editor::{Desktop, HistoryPolicy, Profile};
pub(crate) use settings::{DOCK_WIDTH, TOOL_DIAMETER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Settings,
    Tablet,
    PreviousBrush,
    Stabilize,
    Brushes,
    Reference,
    ToggleReference,
    Resize,
    Lasso,
    ResetSize,
    Rotate,
    HoldRotate,
    HoldPan,
    HoldPick,
    Mirror,
    Straighten,
    Rectangle,
    Ellipse,
    PickLayer,
    AlphaLock,
    SelectOpaque,
    Line,
    Fill,
    Select,
    Deselect,
    Clear,
    Duplicate,
    Rename,
    History,
    Colors,
    Swap,
    ZoomIn,
    ZoomOut,
    Training,
    Home,
    Canvas,
    Panel,
    Studio,
    Library,
    Dock,
    Layouts,
    Brush,
    Eraser,
    Hand,
    Picker,
    Smaller,
    Larger,
    Fit,
    Undo,
    Redo,
    NewLayer,
    LayerMenu,
    VectorLayer,
    ShadowLayer,
    LightLayer,
    CycleBlend,
    Object,
    StylePath,
    LockLayer,
    FillSource,
    Visibility,
    Up,
    Down,
    Delete,
    New,
    Save,
    Export,
    Open,
    Focus,
    QuickKeys,
}

use Command::*;

const DEFAULTS: &[(Command, &str, &str)] = &[
    (Settings, "Editor settings", "Ctrl+,"),
    (Reference, "Set reference image", "Ctrl+I"),
    (ToggleReference, "Toggle reference", ", R"),
    (Resize, "Canvas size and infinite mode", "Ctrl+Shift+R"),
    (Lasso, "Lasso", "Q"),
    (Tablet, "Pen and touch", ", P"),
    (PreviousBrush, "Previous brush", "W"),
    (Stabilize, "Cycle stroke smoothing", "Z"),
    (Brushes, "Brush library", "P"),
    (Rotate, "Rotate view", "Ctrl+R"),
    (HoldRotate, "Hold to rotate", "R"),
    (HoldPan, "Hold to pan", "Space"),
    (HoldPick, "Hold to sample", "D"),
    (ResetSize, "Restore brush or eraser size", ", B"),
    (Mirror, "Flip view", "M"),
    (Straighten, "Reset rotation", "9"),
    (Rectangle, "Rectangle outline", "T"),
    (Ellipse, "Ellipse outline", "O"),
    (PickLayer, "Pick layer under cursor", "F"),
    (AlphaLock, "Lock transparent pixels", ", D"),
    (SelectOpaque, "Select opaque pixels in frame", ", O"),
    (Line, "Straight line", "U"),
    (Fill, "Contiguous fill", "G"),
    (Select, "Marquee", "S"),
    (Deselect, "Deselect", "Ctrl+D"),
    (Clear, "Clear pixels", "Backspace"),
    (Duplicate, "Duplicate layer", "Ctrl+J"),
    (Rename, "Rename layer", ", N"),
    (History, "History", ", H"),
    (Colors, "Color mixer", "C"),
    (Swap, "Swap colors", "X"),
    (ZoomIn, "Zoom in", "="),
    (ZoomOut, "Zoom out", "-"),
    (Training, "Go to Training", "Ctrl+3"),
    (Home, "Go to Home", "Ctrl+1"),
    (Canvas, "Go to Canvas", "Ctrl+2"),
    (Panel, "Color and layers", "L"),
    (Studio, "Create brush", "Ctrl+B"),
    (Library, "Projects and templates", "Ctrl+Shift+S"),
    (Dock, "Switch panel side", ", L"),
    (Layouts, "Edit workspace layouts", ", W"),
    (Brush, "Brush", "B"),
    (Eraser, "Eraser", "E"),
    (Hand, "Hand", "H"),
    (Picker, "Picker", "I"),
    (Smaller, "Smaller brush or eraser", "["),
    (Larger, "Larger brush or eraser", "]"),
    (Fit, "Fit", "0"),
    (Undo, "Undo", "Ctrl+Z"),
    (Redo, "Redo", "Ctrl+Shift+Z"),
    (LayerMenu, "Choose layer type", ", T"),
    (VectorLayer, "New vector layer", ", V"),
    (ShadowLayer, "New shadow layer", ", S"),
    (LightLayer, "New light layer", ", I"),
    (CycleBlend, "Change blend mode", ", M"),
    (Object, "Move vector path", "A"),
    (StylePath, "Style selected path", ", A"),
    (NewLayer, "New layer", "Ctrl+Shift+N"),
    (LockLayer, "Lock layer content", ", K"),
    (FillSource, "Toggle fill source", ", G"),
    (Visibility, "Toggle layer visibility", "V"),
    (Up, "Move layer up", "Ctrl+]"),
    (Down, "Move layer down", "Ctrl+["),
    (Delete, "Delete layer", "Delete"),
    (New, "New", "Ctrl+N"),
    (Export, "Export PNG", "Ctrl+Shift+E"),
    (Save, "Save", "Ctrl+S"),
    (Open, "Open", "Ctrl+O"),
    (Focus, "Focus mode", "Tab"),
    (QuickKeys, "Quick keys", "Ctrl+K"),
];

#[derive(Debug, Clone)]
pub struct Binding {
    pub command: Command,
    pub label: &'static str,
    pub chord: String,
}

#[derive(Debug)]
pub struct Keymap(Vec<Binding>);

impl Default for Keymap {
    fn default() -> Self {
        Self(
            DEFAULTS
                .iter()
                .map(|&(command, label, chord)| Binding {
                    command,
                    label,
                    chord: chord.into(),
                })
                .collect(),
        )
    }
}

impl Keymap {
    pub fn encode(&self) -> String {
        self.0
            .iter()
            .map(|b| format!("{:?}={}\n", b.command, b.chord))
            .collect()
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut map = Self::default();
        let mut seen = BTreeSet::new();
        for line in text.lines() {
            let (id, key) = line.split_once('=')?;
            if !seen.insert(id)
                || key.is_empty()
                || key.len() > 32
                || !key.is_ascii()
                || key.chars().any(char::is_control)
            {
                return None;
            }
            let b = map
                .0
                .iter_mut()
                .find(|b| format!("{:?}", b.command) == id)?;
            if b.command == QuickKeys && key != "Ctrl+K" {
                return None;
            }
            b.chord = key.into();
        }
        // An older profile may use a new default key for a different action.
        // Preserve explicit assignments and give new actions unused leader chords.
        for &(command, _, default) in DEFAULTS {
            let current = &map.binding(command).chord;
            let retired = current == "Alt";
            let missing = !seen.contains(format!("{command:?}").as_str());
            let collision = map
                .0
                .iter()
                .any(|b| b.command != command && b.chord == default);
            if retired || (missing && collision) {
                let fallback = std::iter::once(default.to_owned())
                    .chain(('A'..='Z').map(|c| format!(", {c}")))
                    .find(|key| map.resolve(key).is_none())?;
                map.0.iter_mut().find(|b| b.command == command)?.chord = fallback;
            }
        }
        if map
            .0
            .iter()
            .any(|b| map.resolve(&b.chord) != Some(b.command))
        {
            return None;
        }
        Some(map)
    }

    pub fn binding(&self, c: Command) -> &Binding {
        self.0
            .iter()
            .find(|b| b.command == c)
            .expect("every command has one binding")
    }

    pub fn resolve(&self, key: &str) -> Option<Command> {
        self.0.iter().find(|b| b.chord == key).map(|b| b.command)
    }

    pub fn matches(&self, query: &str) -> impl Iterator<Item = &Binding> {
        let query = query.to_lowercase();
        self.0
            .iter()
            .filter(move |b| b.label.to_lowercase().contains(&query))
    }

    pub fn rebind(&mut self, command: Command, key: String) -> Result<(), String> {
        if let Some(other) = self.resolve(&key)
            && other != command
        {
            return Err(format!(
                "{key} is assigned to {}. Press another key.",
                self.binding(other).label
            ));
        }
        if command == QuickKeys
            || matches!(key.as_str(), "Ctrl+K" | "Ctrl+W" | "Ctrl+Q" | "Alt+Tab")
        {
            return Err("Reserved shortcut. Press another key.".into());
        }
        if let Some(b) = self.0.iter_mut().find(|b| b.command == command) {
            b.chord = key
        }
        Ok(())
    }
}

pub fn chord(event: &KeyboardEvent) -> Option<String> {
    let m = event.modifiers;
    if m.meta() || event.is_composing {
        return None;
    }
    let mut result = String::new();
    if m.ctrl() {
        result.push_str("Ctrl+")
    }
    if m.alt() {
        result.push_str("Alt+")
    }
    if m.shift() {
        result.push_str("Shift+")
    }
    match &event.key {
        Key::Character(s) if s == " " => result.push_str("Space"),
        Key::Named(NamedKey::Backspace) => result.push_str("Backspace"),
        Key::Character(s) if s.len() == 1 && s.as_bytes()[0].is_ascii_graphic() => {
            result.push(char::from(s.as_bytes()[0].to_ascii_uppercase()));
        }
        Key::Character(s) if !m.alt() && !s.is_ascii() => {
            let mut chars = s.chars();
            if !chars.next().is_some_and(char::is_alphabetic) || chars.next().is_some() {
                return None;
            }
            result.push(physical_letter(event.code)?);
        }
        Key::Named(NamedKey::Unidentified) if !m.alt() => {
            result.push(physical_letter(event.code)?);
        }
        Key::Named(NamedKey::Delete) => result.push_str("Delete"),
        Key::Named(NamedKey::Tab) => result.push_str("Tab"),
        _ => return None,
    }
    Some(result)
}

fn physical_letter(code: Code) -> Option<char> {
    // DOM-style key codes identify US letter positions across keyboard layouts.
    use Code::*;
    Some(match code {
        KeyA => 'A',
        KeyB => 'B',
        KeyC => 'C',
        KeyD => 'D',
        KeyE => 'E',
        KeyF => 'F',
        KeyG => 'G',
        KeyH => 'H',
        KeyI => 'I',
        KeyJ => 'J',
        KeyK => 'K',
        KeyL => 'L',
        KeyM => 'M',
        KeyN => 'N',
        KeyO => 'O',
        KeyP => 'P',
        KeyQ => 'Q',
        KeyR => 'R',
        KeyS => 'S',
        KeyT => 'T',
        KeyU => 'U',
        KeyV => 'V',
        KeyW => 'W',
        KeyX => 'X',
        KeyY => 'Y',
        KeyZ => 'Z',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use xilem::masonry::core::keyboard::Modifiers;

    #[test]
    fn physical_letters_use_the_current_keymap_when_the_logical_key_is_unavailable() {
        let mut keys = Keymap::default();
        let mut event = KeyboardEvent::key_down(Key::Character("у".into()), Code::KeyE);
        let resolve = |keys: &Keymap, event: &KeyboardEvent| {
            chord(event).as_deref().and_then(|key| keys.resolve(key))
        };

        assert_eq!(resolve(&keys, &event), Some(Eraser));
        event.key = Key::Character("b".into());
        assert_eq!(resolve(&keys, &event), Some(Brush));
        event.key = Key::Named(NamedKey::Unidentified);
        assert_eq!(resolve(&keys, &event), Some(Eraser));

        keys.rebind(Eraser, "J".into()).unwrap();
        keys.rebind(Brush, "E".into()).unwrap();
        assert_eq!(resolve(&keys, &event), Some(Brush));
        event.code = Code::KeyJ;
        assert_eq!(resolve(&keys, &event), Some(Eraser));

        event.key = Key::Character("о".into());
        event.modifiers = Modifiers::CONTROL | Modifiers::ALT;
        assert_eq!(chord(&event), None);
        event.modifiers = Modifiers::default();
        event.is_composing = true;
        assert_eq!(chord(&event), None);
    }

    #[test]
    fn conflicts_do_not_unbind_either_command() {
        let mut keys = Keymap::default();
        for &(command, _, chord) in DEFAULTS {
            assert_eq!(keys.resolve(chord), Some(command))
        }
        assert!(keys.rebind(Brush, "E".into()).is_err());
        assert_eq!(keys.resolve("B"), Some(Brush));
        assert_eq!(keys.resolve("E"), Some(Eraser));
        assert!(keys.rebind(Brush, "W".into()).is_err());
        keys.rebind(Brush, "J".into()).unwrap();
        assert_eq!(keys.resolve("J"), Some(Brush));
        assert_eq!(keys.resolve("B"), None);
    }

    #[test]
    fn profiles_reserve_alt_for_the_os_and_keep_personal_keys() {
        let regular = Keymap::decode("HoldPick=Alt\n").unwrap();
        assert_eq!(regular.resolve("D"), Some(HoldPick));
        let custom = Keymap::decode("Brush=D\nHoldPick=Alt\nEraser=P\n").unwrap();
        assert_eq!(custom.resolve("D"), Some(Brush));
        assert_eq!(custom.resolve("P"), Some(Eraser));
        assert_eq!(custom.resolve("Alt"), None);
        assert_eq!(
            custom.resolve(&custom.binding(HoldPick).chord),
            Some(HoldPick)
        );
        assert!(Keymap::decode("Brush=G\nEraser=G\n").is_none());
    }
}
