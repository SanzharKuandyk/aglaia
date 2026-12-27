//! Cohesive UI and application subsystems owned by `App`.
//! Grouping related fields keeps window layout, color picking, brush editing,
//! shortcut handling and document I/O decoupled and easy to reason about.

use std::time::Instant;

use xilem::{
    kurbo::{Point, Size},
    masonry::core::keyboard::Code,
    tokio::sync::mpsc::UnboundedSender,
};

use crate::{
    brush::Shelf,
    config::{Command, Keymap},
    document::{Blend, ColorSetId, LayerId},
    workspace::{ExportFormat, Location, Request},
};

use super::{
    destinations::Destinations,
    layout::{self, LayerDrag, PreviewCache, TestPad},
};

pub(super) const DEFAULT_WINDOW_WIDTH: f64 = 1280.;
pub(super) const DEFAULT_WINDOW_HEIGHT: f64 = 800.;
pub(super) const MIN_WINDOW_WIDTH: f64 = 520.;
pub(super) const MIN_WINDOW_HEIGHT: f64 = 560.;
pub(super) const COMPACT_WIDTH_PX: f64 = 850.;
pub(super) const NARROW_WIDTH_PX: f64 = 680.;
pub(super) const ROOMY_WIDTH_PX: f64 = 1160.;
pub(super) const SHORT_HEIGHT_PX: f64 = 680.;

/// Window dimensions, responsive breakpoints and dock visibility flags.
pub(super) struct ViewportMetrics {
    pub width: f64,
    pub height: f64,
    pub compact: bool,
    pub narrow: bool,
    pub roomy: bool,
    pub short: bool,
    pub show_inspector: bool,
    pub focus_mode: bool,
    pub layers_only: bool,
    pub panel_heights: [f64; 3],
}

impl Default for ViewportMetrics {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
            compact: false,
            narrow: false,
            roomy: true,
            short: false,
            show_inspector: true,
            focus_mode: false,
            layers_only: false,
            panel_heights: [0.; 3],
        }
    }
}

impl ViewportMetrics {
    /// Update measured window size and recompute responsive layout flags.
    pub fn resize(&mut self, size: Size) {
        self.width = size.width;
        self.height = size.height;
        let compact = size.width < COMPACT_WIDTH_PX;
        if self.compact != compact {
            self.show_inspector = !compact;
        }
        self.compact = compact;
        self.narrow = size.width < NARROW_WIDTH_PX;
        self.roomy = size.width >= ROOMY_WIDTH_PX;
        self.short = size.height < SHORT_HEIGHT_PX;
    }
}

#[derive(Clone, Copy)]
pub(super) enum ColorDrag {
    Hue,
    Tone,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HexEditTarget {
    DockPrimary,
    MixerPrimary,
    MixerSecondary,
}

/// Active quick swatches, secondary ink, project color sets UI and Color Sheet drawer state.
pub(super) struct ColorState {
    pub palette: [[u8; 3]; 7],
    pub used_colors: Vec<[u8; 3]>,
    pub store_swatch: bool,
    pub prune_swatch: bool,
    pub secondary: [u8; 4],
    pub drag: Option<ColorDrag>,
    pub last_hue: f64,
    pub last_saturation: f64,
    pub hex_edit: Option<HexEditTarget>,
    pub hex_text: String,
    pub hex_error: bool,
    pub hex_last_click: Option<(HexEditTarget, Instant)>,
    pub active_set: Option<ColorSetId>,
    pub new_set_name: String,
    pub sheet_open: bool,
    pub sheet_all: bool,
}

impl Default for ColorState {
    fn default() -> Self {
        Self {
            palette: layout::PALETTE,
            used_colors: Vec::new(),
            store_swatch: false,
            prune_swatch: false,
            secondary: [255; 4],
            drag: None,
            last_hue: 0.,
            last_saturation: 0.,
            hex_edit: None,
            hex_text: String::new(),
            hex_error: false,
            hex_last_click: None,
            active_set: None,
            new_set_name: String::new(),
            sheet_open: false,
            sheet_all: false,
        }
    }
}

/// Brush catalog, studio preview cache, test pad and brush persistence state.
pub(super) struct BrushUi {
    pub shelf: Shelf,
    pub saved_tools: Option<String>,
    pub name: String,
    pub previews: PreviewCache,
    pub test_pad: TestPad,
    pub writing: bool,
    pub size_preview: bool,
}

impl BrushUi {
    pub fn new(shelf: Shelf) -> Self {
        Self {
            shelf,
            saved_tools: None,
            name: String::new(),
            previews: PreviewCache::default(),
            test_pad: TestPad::default(),
            writing: false,
            size_preview: false,
        }
    }
}

/// Remappable keymap, multi-chord prefix, held temporary tool and save tracking.
#[derive(Default)]
pub(super) struct ShortcutState {
    pub map: Keymap,
    pub prefix: String,
    pub held: Option<Code>,
    pub shift: bool,
    pub writes: usize,
    pub file_ready: bool,
    pub loading: bool,
}

/// Save/load form fields for library folders and templates.
pub(super) struct LibraryForm {
    pub folder: String,
    pub name: String,
    pub private: bool,
    pub template: bool,
}

impl Default for LibraryForm {
    fn default() -> Self {
        Self {
            folder: "Sketches".into(),
            name: String::new(),
            private: true,
            template: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PendingTarget {
    Canvas(u64),
    Practice(u64),
}

/// Background worker channel, in-flight job tracking and save/export state.
pub(super) struct DocumentIo {
    pub jobs: Option<UnboundedSender<Request>>,
    pub pending: Option<Command>,
    pub pending_target: Option<PendingTarget>,
    pub saved_revision: Option<u64>,
    pub target: Option<Location>,
    pub library: LibraryForm,
    pub destinations: Destinations,
    pub export_path: String,
    pub export_format: ExportFormat,
    pub transparent: bool,
    pub private_origin: bool,
    pub home_preview: bool,
    pub generation: u64,
}

impl Default for DocumentIo {
    fn default() -> Self {
        Self {
            jobs: None,
            pending: None,
            pending_target: None,
            saved_revision: Some(0),
            target: None,
            library: LibraryForm::default(),
            destinations: Destinations::default(),
            export_path: String::new(),
            export_format: ExportFormat::Png,
            transparent: false,
            private_origin: false,
            home_preview: false,
            generation: 0,
        }
    }
}

/// Transient state for floating layer menus, layer drag-reorder and view toggles.
#[derive(Default)]
pub(super) struct LayerUi {
    pub blend_open: bool,
    pub blend_preview: Option<Blend>,
    pub brushes_open: bool,
    pub quick_actions_open: bool,
    pub quick_actions_at: Option<Point>,
    pub value_check: bool,
    pub picking_layer: bool,
    pub drag: Option<LayerDrag>,
    pub last_click: Option<(LayerId, Instant)>,
    pub rename_text: String,
}

impl LayerUi {
    pub fn close_blend(&mut self) {
        self.blend_open = false;
        self.blend_preview = None;
    }

    pub fn close_quick_actions(&mut self) {
        self.quick_actions_open = false;
        self.quick_actions_at = None;
    }
}
