//! A workspace changes the editor chrome only. Drafts live in the overlay,
//! so closing it always discards the preview without touching the document.
use std::{
    io::{self, ErrorKind},
    ops::RangeInclusive,
};

use crate::{config::EditorConfig, workspace::Request};

use super::{App, Overlay};

mod storage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Panel {
    Color,
    Brushes,
    Layers,
}

impl Panel {
    pub const ALL: [Self; 3] = [Self::Color, Self::Brushes, Self::Layers];

    pub fn label(self) -> &'static str {
        match self {
            Self::Color => "Color",
            Self::Brushes => "Brushes",
            Self::Layers => "Layers",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LayoutSpec {
    pub width: u16,
    pub left: bool,
    pub order: [Panel; 3],
    // Zero follows the available window height.
    pub brush_rows: u8,
    pub layer_rows: u8,
    pub wheel_px: u16,
}

impl LayoutSpec {
    pub const LAYER_ROWS: RangeInclusive<u8> = 2..=12;
    pub const ROWS: RangeInclusive<u8> = 2..=8;
    pub const WHEEL: RangeInclusive<u16> = 96..=192;

    pub fn standard(config: EditorConfig) -> Self {
        Self {
            width: config.dock_width_px,
            left: false,
            order: Panel::ALL,
            brush_rows: 0,
            layer_rows: 0,
            wheel_px: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NamedLayout {
    name: String,
    spec: LayoutSpec,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Layouts {
    saved: Vec<NamedLayout>,
    // Zero is always the built-in, which follows editor.txt.
    active: usize,
    pub flipped: bool,
    writable: bool,
    pub pending: usize,
}

pub(super) struct LayoutDraft {
    pub index: usize,
    pub name: String,
    pub spec: LayoutSpec,
    pub selected: Panel,
    pub error: &'static str,
    pub deleting: bool,
    pub drop_target: Option<Panel>,
}

impl LayoutDraft {
    pub fn position(&self) -> usize {
        self.spec
            .order
            .iter()
            .position(|&p| p == self.selected)
            .expect("complete panel order")
    }

    pub fn move_to(&mut self, target: usize) {
        let position = self.position();
        if target < self.spec.order.len() {
            self.spec.order.swap(position, target);
        }
    }
}

impl Layouts {
    const MAX_SAVED: usize = 16;
    const DEFAULT: &str = "Default";

    pub fn len(&self) -> usize {
        1 + self.saved.len()
    }

    pub fn name(&self, index: usize) -> &str {
        if index == 0 {
            Self::DEFAULT
        } else {
            &self.saved[index - 1].name
        }
    }

    fn spec(&self, index: usize, config: EditorConfig) -> LayoutSpec {
        if index == 0 {
            LayoutSpec::standard(config)
        } else {
            self.saved[index - 1].spec
        }
    }

    fn draft(&self, index: usize, config: EditorConfig) -> LayoutDraft {
        LayoutDraft {
            index,
            name: if index == 0 {
                String::new()
            } else {
                self.name(index).to_owned()
            },
            spec: self.spec(index, config),
            selected: Panel::Brushes,
            error: "",
            deleting: false,
            drop_target: None,
        }
    }

    fn validate_name(&self, name: &str, index: usize) -> Result<(), &'static str> {
        if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
            return Err("Use 1–24 printable characters.");
        }
        if (0..self.len())
            .any(|i| (i != index || i == 0) && self.name(i).to_lowercase() == name.to_lowercase())
        {
            return Err("That name is already in use.");
        }
        Ok(())
    }

    fn apply(&mut self, draft: &LayoutDraft, config: EditorConfig) -> Result<(), &'static str> {
        let name = draft.name.trim();
        if draft.index == 0 && name.is_empty() && draft.spec == LayoutSpec::standard(config) {
            self.active = 0;
        } else {
            self.validate_name(name, draft.index)?;
            if draft.index > 0 && name.to_lowercase() == self.name(draft.index).to_lowercase() {
                self.saved[draft.index - 1].name = name.into();
                self.saved[draft.index - 1].spec = draft.spec;
                self.active = draft.index;
            } else {
                if self.saved.len() >= Self::MAX_SAVED {
                    return Err("Remove a layout to save another.");
                }
                self.saved.push(NamedLayout {
                    name: name.to_owned(),
                    spec: draft.spec,
                });
                self.active = self.saved.len();
            }
        }
        self.flipped = false;
        Ok(())
    }
}

impl App {
    pub(super) fn layout_spec(&self) -> LayoutSpec {
        if let Overlay::Layouts(draft) = &self.overlay {
            return draft.spec;
        }
        let mut spec = self.layouts.spec(self.layouts.active, self.config);
        spec.left ^= self.layouts.flipped;
        spec
    }

    pub(super) fn layout_selection(&self) -> Option<Panel> {
        match &self.overlay {
            Overlay::Layouts(draft) => Some(draft.selected),
            _ => None,
        }
    }

    pub(super) fn select_panel(&mut self, panel: Panel) {
        self.edit_layout(|draft| draft.selected = panel);
    }

    pub(super) fn edit_layout(&mut self, change: impl FnOnce(&mut LayoutDraft)) {
        if let Overlay::Layouts(draft) = &mut self.overlay {
            draft.deleting = false;
            draft.error = "";
            change(draft);
        }
    }

    pub(super) fn open_layouts(&mut self) {
        let mut draft = self.layouts.draft(self.layouts.active, self.config);
        draft.spec = self.layout_spec();
        self.overlay = Overlay::Layouts(draft);
    }

    pub(super) fn preview_layout(&mut self, index: usize) {
        if index < self.layouts.len() {
            self.overlay = Overlay::Layouts(self.layouts.draft(index, self.config));
        }
    }

    pub(super) fn apply_layout(&mut self) {
        let Overlay::Layouts(draft) = &mut self.overlay else {
            return;
        };
        if draft.deleting && draft.index > 0 {
            self.layouts.saved.remove(draft.index - 1);
            self.layouts.active = 0;
            self.layouts.flipped = false;
        } else if let Err(error) = self.layouts.apply(draft, self.config) {
            draft.error = error;
            return;
        }
        self.overlay = Overlay::None;
        self.viewport.focus_mode = false;
        self.viewport.show_inspector = true;
        self.viewport.layers_only = false;
        self.notice.clear();
        if self.layouts.writable
            && self.io.jobs.as_ref().is_some_and(|tx| {
                tx.send(Request::WriteLayouts(self.layouts.encode()))
                    .is_ok()
            })
        {
            self.layouts.pending += 1;
        } else {
            self.notice = "Layout applied for this session only".into();
        }
    }

    pub(super) fn layouts_loaded(&mut self, result: io::Result<String>) {
        // A live draft is separate from the loaded list. Preserve a layout
        // already applied before the worker finished reading.
        if !self.layouts.saved.is_empty() {
            return;
        }
        match result {
            Ok(data) => match Layouts::decode(&data) {
                Some(layouts) => self.layouts = layouts,
                None => self.notice = "Invalid layouts.v1. Saving layouts disabled.".into(),
            },
            Err(e) if e.kind() == ErrorKind::NotFound => self.layouts.writable = true,
            Err(_) => self.notice = "Cannot read layouts.v1. Saving layouts disabled.".into(),
        }
    }
}

#[cfg(test)]
mod tests;
