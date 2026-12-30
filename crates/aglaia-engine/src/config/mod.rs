use xilem::masonry::core::keyboard::{Code, Key, KeyboardEvent, NamedKey};

#[cfg(test)]
mod brush_presets;
#[cfg(test)]
mod compile;
mod editor;
mod keys;
mod settings;

pub use editor::{Desktop, EditorConfig, HistoryPolicy, Profile};
pub use keys::{Binding, Group, Keymap, MAX_CHORDS, MAX_STEPS};
pub use settings::{DOCK_WIDTH, TOOL_DIAMETER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Preset(usize),
    Swatch(usize),
    Opacity(u8),
    Smoothing(u8),
    Macro(u8),
    LayerAbove,
    LayerBelow,
    LayersOnly,
    Settings,
    Tablet,
    PreviousBrush,
    Stabilize,
    Brushes,
    Reference,
    ToggleReference,
    PasteLayer,
    PasteReference,
    Rasterize,
    Resize,
    Lasso,
    ResetSize,
    Rotate,
    HoldRotate,
    HoldPan,
    HoldZoom,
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
    Transform,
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
    NewFolder,
    LayerMenu,
    VectorLayer,
    ShadowLayer,
    LightLayer,
    CycleBlend,
    Object,
    StylePath,
    SmoothPath,
    ThickenPath,
    ThinPath,
    LockLayer,
    ClipLayer,
    MarkReference,
    ValueCheck,
    Finish,
    Liquify,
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
    QuickActions,
    Cookbook,
    Palette,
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
    (HoldZoom, "Hold and drag to zoom", "Ctrl+Space"),
    (HoldPan, "Hold to pan", "Space"),
    (HoldPick, "Hold to sample", "D"),
    (ResetSize, "Restore brush or eraser size", ", B"),
    (Mirror, "Flip view", "F"),
    (Straighten, "Reset rotation", "9"),
    (Rectangle, "Rectangle outline", "T"),
    (Ellipse, "Ellipse outline", "O"),
    (PickLayer, "Pick layer under cursor", ", F"),
    (AlphaLock, "Lock transparent pixels", ", D"),
    (SelectOpaque, "Select opaque pixels in frame", ", O"),
    (Line, "Straight line", "U"),
    (Fill, "Contiguous fill", "G"),
    (Select, "Marquee", "M"),
    (Transform, "Transform selection", "Ctrl+T"),
    (Deselect, "Deselect", "Ctrl+D"),
    (Clear, "Clear pixels", "Backspace"),
    (Duplicate, "Duplicate layer", "Ctrl+J"),
    (Rename, "Rename layer", ", N"),
    (History, "History", ", H"),
    (Colors, "Color mixer", "C"),
    (Palette, "Color sheet", "Shift+C"),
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
    (Object, "Transform image or move path", "A"),
    (PasteLayer, "Paste image layer", "Ctrl+V"),
    (PasteReference, "Paste reference", "Ctrl+Shift+V"),
    (Rasterize, "Rasterize image", ""),
    (StylePath, "Style selected path", ", A"),
    (SmoothPath, "Smooth selected path", ""),
    (ThickenPath, "Thicken selected path", ""),
    (ThinPath, "Thin selected path", ""),
    (NewLayer, "New layer", "Ctrl+Shift+N"),
    (NewFolder, "New folder", "Ctrl+G"),
    (LockLayer, "Lock layer content", ", K"),
    (ClipLayer, "Clip to layer below", ", C"),
    (ValueCheck, "Grayscale value check", ", U"),
    (Finish, "Finish and color adjust", ", E"),
    (Liquify, "Liquify warp", ", Q"),
    (FillSource, "Cycle fill source", ", G"),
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
    (QuickActions, "Quick actions", "K"),
    (Cookbook, "Cookbook guide", "F1"),
    (LayerAbove, "Select layer above", ""),
    (LayerBelow, "Select layer below", ""),
    (LayersOnly, "Expand or collapse layers", ""),
    (MarkReference, "Toggle layer as fill reference", ""),
];

impl Command {
    pub fn tool_label(self) -> &'static str {
        DEFAULTS
            .iter()
            .find(|item| item.0 == self)
            .expect("tool has a default label")
            .1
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
        Key::Named(NamedKey::Paste) if m.ctrl() => result.push('V'),
        Key::Named(NamedKey::Backspace) => result.push_str("Backspace"),
        Key::Character(s) if s.len() == 1 && s.as_bytes()[0].is_ascii_graphic() => {
            result.push(char::from(s.as_bytes()[0].to_ascii_uppercase()));
        }
        Key::Character(s) if !m.alt() && !s.is_ascii() => {
            let mut chars = s.chars();
            if chars.next().is_none() || chars.next().is_some() {
                return None;
            }
            result.push(physical_key(event.code)?);
        }
        Key::Named(NamedKey::Unidentified) if !m.alt() => {
            result.push(physical_key(event.code)?);
        }
        Key::Named(NamedKey::Delete) => result.push_str("Delete"),
        Key::Named(NamedKey::Tab) => result.push_str("Tab"),
        Key::Named(key) => {
            use NamedKey::*;
            match key {
                F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12 | F13 | F14 | F15
                | F16 | F17 | F18 | F19 | F20 | F21 | F22 | F23 | F24 | ArrowUp | ArrowDown
                | ArrowLeft | ArrowRight | Home | End | PageUp | PageDown | Insert => {
                    result.push_str(&format!("{key:?}"))
                }
                _ => return None,
            }
        }
        _ => return None,
    }
    Some(result)
}

fn physical_key(code: Code) -> Option<char> {
    // DOM-style key codes identify US key positions across keyboard layouts
    // (so brackets, comma prefixes, zoom keys and letters work on non-Latin layouts).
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
        BracketLeft => '[',
        BracketRight => ']',
        Comma => ',',
        Period => '.',
        Minus => '-',
        Equal => '=',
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

        // Bracket and comma hotkeys must also work on Cyrillic / non-Latin layouts.
        let smaller = KeyboardEvent::key_down(Key::Character("х".into()), Code::BracketLeft);
        let larger = KeyboardEvent::key_down(Key::Character("ъ".into()), Code::BracketRight);
        assert_eq!(resolve(&keys, &smaller), Some(Smaller));
        assert_eq!(resolve(&keys, &larger), Some(Larger));
    }

    #[test]
    fn conflicts_do_not_unbind_either_command() {
        let mut keys = Keymap::default();
        for &(command, _, chord) in DEFAULTS {
            if chord.is_empty() {
                continue;
            }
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
