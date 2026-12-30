//! Central command dispatcher routing toolbar, menu, shortcut and macro actions
//! to focused navigation, document, view, layer and tool handlers.

use crate::{
    config::Command,
    document::Blend,
    editor::{Tool, TransformMode},
    workspace::{ExportFormat, Purpose, Request, SaveMode},
};

use super::FrameForm;
use super::{
    App, Intent, Overlay, Page, QuickKeys as QuickKeysState, widgets::last_canvas_pointer,
};

const ZOOM_IN_FACTOR: f64 = 1.25;
const ZOOM_OUT_FACTOR: f64 = 0.8;

impl App {
    /// A worker may be preparing a change for the active document. Keep
    /// pointer, keyboard and dock actions from changing its target meanwhile.
    pub(super) fn document_pending(&self) -> bool {
        use Command::{Fill, Open, PasteLayer, Rasterize};
        matches!(self.io.pending, Some(Open | Fill | PasteLayer | Rasterize))
    }

    fn add_layer(&mut self, vector: bool, blend: Blend) {
        let session = &mut self.drawing_editor().session;
        if vector {
            session.set_selection("Deselect", None);
        }
        match session.create_layer(vector, blend) {
            Ok(()) => {
                session.tool = Tool::Brush;
            }
            Err(error) => self.notice = error.into(),
        }
    }

    pub(super) fn dispatch(&mut self, command: Command) {
        use Command::*;
        self.mark_chrome_dirty();
        if self.io.pending == Some(Library)
            || self.layer_ui.drag.is_some()
            || self.drawing_editor().busy()
            || self.pen.erasing()
            || !matches!(self.overlay, Overlay::None)
            || self.shortcuts.held.is_some()
            || self.document_pending()
            || (matches!(command, PasteLayer | PasteReference | Rasterize)
                && !self.is_drawing_surface())
        {
            return;
        }
        self.prepare_dispatch(command);
        if self.page == Page::Training && self.training.practice.is_none() {
            // Training Hub only allows page navigation and app-level overlays.
            if !matches!(
                command,
                Home | Training | Canvas | QuickKeys | Cookbook | Settings
            ) {
                self.notice = crate::text::training::NOTICE_SWITCH_CANVAS.into();
                return;
            }
        }
        if !matches!(
            command,
            Training
                | Home
                | Canvas
                | QuickKeys
                | Cookbook
                | Save
                | New
                | Open
                | Library
                | Settings
        ) && !self.is_practicing()
        {
            self.page = Page::Canvas;
        }
        if self.dispatch_navigation_and_io(command)
            || self.dispatch_view_and_panels(command)
            || self.dispatch_layer(command)
        {
            return;
        }
        self.dispatch_tool_and_brush(command);
    }

    fn prepare_dispatch(&mut self, command: Command) {
        use Command::*;
        self.hint = None;
        if !matches!(command, Smaller | Larger | ResetSize) {
            self.brushes.size_preview = false;
        }
        if !matches!(
            command,
            ClipLayer
                | MarkReference
                | LockLayer
                | AlphaLock
                | LayerAbove
                | LayerBelow
                | Visibility
                | Up
                | Down
                | Duplicate
                | NewLayer
                | NewFolder
                | ValueCheck
        ) {
            self.layer_ui.close_blend();
        }
        if command != QuickActions {
            self.layer_ui.close_quick_actions();
        }
        if matches!(
            command,
            Home | Training
                | Settings
                | Studio
                | Layouts
                | QuickKeys
                | Cookbook
                | Library
                | New
                | Open
                | Export
        ) {
            self.layer_ui.brushes_open = false;
        }
        self.color.hex_edit = None;
        self.color.hex_error = false;
        self.collection.starting = false;
        self.pen.cancel_tap();
        self.layer_ui.picking_layer = command == PickLayer && !self.layer_ui.picking_layer;
        self.notice.clear();
        self.shortcuts.prefix.clear();
    }

    fn dispatch_navigation_and_io(&mut self, command: Command) -> bool {
        use Command::*;
        match command {
            Macro(_) => {
                let steps = self.shortcuts.map.binding(command).steps.clone();
                for step in steps {
                    self.dispatch(step);
                    if !self.notice.is_empty() {
                        break;
                    }
                }
            }
            Settings => {
                self.release_training_thumbs();
                self.flush_activity(false);
                if self.page != Page::Settings {
                    self.previous_page = self.page;
                }
                self.page = Page::Settings;
            }
            Training => {
                self.page = Page::Training;
                self.io.home_preview = false;
                if self.training.practice.is_none()
                    && self.training.hub_tab == super::training::HubTab::Sessions
                {
                    self.request_training_thumbs();
                }
                self.flush_activity(false);
            }
            Home => {
                self.release_training_thumbs();
                self.activity.enter_home();
                self.flush_activity(false);
                self.io.home_preview = false;
                self.collection.reset_view();
                self.page = Page::Home;
            }
            Canvas => {
                self.release_training_thumbs();
                self.page = Page::Canvas;
            }
            Export if self.is_practicing() => {
                self.notice = crate::text::training::NOTICE_SWITCH_CANVAS.into();
            }
            Export if self.io.pending.is_none() => {
                let purpose = match self.io.export_format {
                    ExportFormat::Png => Purpose::ExportPng,
                    ExportFormat::Psd => Purpose::ExportPsd,
                };
                self.io.export_path = self.suggested_path(purpose).to_string_lossy().into_owned();
                self.overlay = Overlay::Export;
            }
            Export => {}
            Library if self.is_practicing() => {
                self.notice = crate::text::training::NOTICE_SWITCH_CANVAS.into();
            }
            Library if self.io.pending.is_none() => {
                self.prepare_library();
                self.overlay = Overlay::Library;
            }
            Library => {}
            New | Open if self.is_practicing() => {
                self.notice = crate::text::training::NOTICE_SWITCH_CANVAS.into();
            }
            New => self.request(Intent::New),
            Open => self.request(Intent::Open),
            Save if self.io.pending.is_some() => {}
            Save if self.is_practicing() => self.overlay = Overlay::SavePractice,
            Save if self.io.private_origin => {
                self.prepare_library();
                self.overlay = Overlay::Library;
            }
            Save if self.io.target.is_none() => self.edit_project(None),
            Save => self.save(SaveMode::Replace),
            QuickKeys if self.shortcuts.loading => self.notice = "Loading shortcuts…".into(),
            QuickKeys => self.overlay = Overlay::Keys(QuickKeysState::default()),
            Cookbook => {
                if self.page == Page::Cookbook {
                    self.brushes.test_pad.clear();
                    self.cookbook.clear_cache();
                    self.page = if self.previous_page == Page::Cookbook {
                        Page::Canvas
                    } else {
                        self.previous_page
                    };
                } else {
                    self.release_training_thumbs();
                    self.flush_activity(false);
                    self.previous_page = self.page;
                    self.brushes.previews.prepare(&self.brushes.shelf);
                    self.brushes.test_pad.clear();
                    if self.cookbook.item.is_none() {
                        let active_name = self.brushes.shelf.active().name.clone();
                        self.cookbook.item =
                            Some(crate::app::layout::CookbookItem::Brush(active_name));
                    }
                    self.page = Page::Cookbook;
                }
            }
            Undo | Redo => {
                self.drawing_editor().travel(command == Redo, 1);
                if self.is_practicing()
                    && let Some(p) = self.training.practice.as_mut()
                {
                    p.refresh_value_ratio();
                }
            }
            _ => return false,
        }
        true
    }

    fn dispatch_view_and_panels(&mut self, command: Command) -> bool {
        use Command::*;
        match command {
            LayersOnly => {
                self.viewport.layers_only = !self.viewport.layers_only;
                self.viewport.show_inspector = true;
                self.viewport.focus_mode = false;
            }
            Tablet => {
                self.brushes.test_pad.clear();
                self.pen.begin_edit();
                self.overlay = Overlay::Tablet;
            }
            Studio => {
                self.brushes.test_pad.manual = false;
                self.brushes.test_pad.clear();
                self.brushes.name.clear();
                self.overlay = Overlay::Studio(self.active_editor().session.brush);
            }
            Brushes => {
                self.layer_ui.brushes_open = !self.layer_ui.brushes_open;
                if self.layer_ui.brushes_open {
                    self.brushes.shelf.open();
                    self.brushes.previews.prepare(&self.brushes.shelf);
                }
            }
            Resize if self.is_practicing() => {
                self.notice = crate::text::training::NOTICE_SWITCH_CANVAS.into();
            }
            Resize => {
                self.frame = FrameForm::from_doc(&self.editor.session.document);
                self.overlay = Overlay::Resize;
            }
            LayerMenu => self.overlay = Overlay::LayerMenu,
            History => {
                if self.drawing_editor().session.has_draft() {
                    if let Err(error) = self.drawing_editor().commit_transform() {
                        self.notice = error.into();
                        return true;
                    }
                    if let Err(error) = self.drawing_editor().session.commit_drafts() {
                        self.notice = error.into();
                        return true;
                    }
                }
                self.overlay = Overlay::Timeline;
            }
            Colors => {
                self.color.store_swatch = false;
                self.overlay = Overlay::Colors;
            }
            Palette => {
                self.color.sheet_open = !self.color.sheet_open;
                self.color.prune_swatch = false;
                if self.color.sheet_open {
                    let active = self.active_editor().session.active();
                    if let Some((set, _)) = self
                        .active_editor()
                        .session
                        .document
                        .effective_color_set(active)
                    {
                        self.color.active_set = Some(set.id);
                    }
                }
            }
            Reference | ToggleReference if self.is_practicing() => {
                self.notice = crate::text::training::NOTICE_SWITCH_CANVAS.into();
            }
            ToggleReference if self.reference.image.is_some() => {
                self.reference.visible = !self.reference.visible;
            }
            Reference | ToggleReference if self.io.pending.is_none() => {
                self.overlay = Overlay::Reference;
            }
            Reference | ToggleReference => self.notice = "Wait for the pending operation".into(),
            Mirror => {
                let canvas = &mut self.drawing_editor().canvas;
                canvas.mirrored = !canvas.mirrored;
            }
            Straighten => self.drawing_editor().canvas.angle = 0.,
            ZoomIn | ZoomOut => {
                let factor = if command == ZoomIn {
                    ZOOM_IN_FACTOR
                } else {
                    ZOOM_OUT_FACTOR
                };
                let canvas = &mut self.drawing_editor().canvas;
                canvas.zoom(canvas.viewport.view_rect().center(), factor);
            }
            Fit => self.drawing_editor().canvas.fit(),
            Layouts => self.open_layouts(),
            Dock => {
                self.layouts.flipped = !self.layouts.flipped;
                self.viewport.show_inspector = true;
                self.viewport.focus_mode = false;
            }
            Panel => {
                if self.is_practicing()
                    && let Some(p) = self.training.practice.as_mut()
                {
                    p.sidebar_open = self.viewport.focus_mode || !p.sidebar_open;
                } else {
                    self.viewport.show_inspector =
                        self.viewport.focus_mode || !self.viewport.show_inspector;
                }
                self.viewport.focus_mode = false;
            }
            Focus => self.viewport.focus_mode = !self.viewport.focus_mode,
            ValueCheck => {
                let on = if self.is_practicing()
                    && let Some(p) = self.training.practice.as_mut()
                {
                    p.value_check = !p.value_check;
                    p.value_check
                } else {
                    self.layer_ui.value_check = !self.layer_ui.value_check;
                    self.layer_ui.value_check
                };
                self.notice = if on {
                    "Grayscale value check on"
                } else {
                    "Grayscale value check off"
                }
                .into();
            }
            QuickActions => {
                if self.layer_ui.quick_actions_open {
                    self.layer_ui.close_quick_actions();
                } else {
                    self.layer_ui.close_blend();
                    self.layer_ui.brushes_open = false;
                    self.layer_ui.quick_actions_open = true;
                    self.layer_ui.quick_actions_at = last_canvas_pointer();
                }
            }
            _ => return false,
        }
        true
    }

    fn dispatch_layer(&mut self, command: Command) -> bool {
        use Command::*;
        match command {
            PasteLayer | PasteReference | Rasterize if self.io.pending.is_some() => {
                self.notice = "Wait for the pending operation".into();
            }
            PasteLayer => self.submit(Request::PasteLayer),
            PasteReference => self.submit(Request::PasteReference),
            Rasterize => match self.drawing_editor().session.prepare_rasterize() {
                Ok(job) => self.submit(Request::Rasterize(job)),
                Err(message) => self.notice = message.into(),
            },
            LayerAbove | LayerBelow => {
                let s = &mut self.drawing_editor().session;
                let layers = &s.document.layers;
                let offset = if command == LayerAbove { 1 } else { -1 };
                if let Some(next) = layers
                    .iter()
                    .position(|l| l.id == s.active())
                    .and_then(|i| i.checked_add_signed(offset))
                    .and_then(|i| layers.get(i))
                {
                    s.select(next.id);
                } else {
                    self.notice = "Reached the end of the layer stack".into();
                }
            }
            NewLayer => self.add_layer(false, Blend::Normal),
            NewFolder => {
                if let Err(error) = self.drawing_editor().session.create_folder() {
                    self.notice = error.into();
                }
            }
            VectorLayer => self.add_layer(true, Blend::Normal),
            ShadowLayer => self.add_layer(false, Blend::Multiply),
            LightLayer => self.add_layer(false, Blend::Screen),
            CycleBlend => {
                let s = &mut self.drawing_editor().session;
                s.set_blend(s.current_layer().blend.next_in_cycle());
            }
            Duplicate => {
                if let Err(error) = self.drawing_editor().session.duplicate() {
                    self.notice = error.into();
                }
            }
            Rename => {
                let s = &self.active_editor().session;
                self.layer_ui.rename_text = s
                    .document
                    .layer(s.active())
                    .expect("active layer")
                    .name
                    .clone();
                self.overlay = Overlay::Rename;
            }
            PickLayer => {}
            AlphaLock => match self.drawing_editor().session.toggle_alpha_lock() {
                Ok(()) => {
                    self.notice = if self.active_editor().session.current_layer().alpha_locked {
                        "Transparency locked"
                    } else {
                        "Transparency unlocked"
                    }
                    .into();
                }
                Err(e) => self.notice = e.into(),
            },
            MarkReference => self.drawing_editor().session.toggle_fill_reference(),
            ClipLayer => {
                if let Err(error) = self.drawing_editor().session.toggle_clip() {
                    self.notice = error.into();
                }
            }
            LockLayer => self.drawing_editor().session.toggle_lock(),
            Visibility => {
                let s = &mut self.drawing_editor().session;
                let active = s.active();
                s.toggle(active);
            }
            Up => self.drawing_editor().session.move_layer(1),
            Down => self.drawing_editor().session.move_layer(-1),
            Delete => {
                self.layer_ui.last_click = None;
                if let Err(msg) = self.drawing_editor().session.delete_layer() {
                    self.notice = msg.into();
                }
            }
            Finish => {
                if self.drawing_editor().session.finish_draft().is_some() {
                    self.drawing_editor().session.cancel_finish();
                } else {
                    self.layer_ui.close_blend();
                    if let Err(error) = self.drawing_editor().session.begin_finish() {
                        self.notice = error.into();
                    }
                }
            }
            Liquify => {
                if self.drawing_editor().session.liquify_draft().is_some() {
                    self.drawing_editor().session.cancel_liquify();
                } else {
                    self.layer_ui.close_blend();
                    if let Err(error) = self.drawing_editor().session.begin_liquify() {
                        self.notice = error.into();
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn dispatch_tool_and_brush(&mut self, command: Command) {
        use Command::*;
        // Switching directly to a drawing/selection tool naturally finishes an active
        // transform (or exits an untouched liquify session) instead of trapping the artist.
        if matches!(
            command,
            Brush
                | Eraser
                | Line
                | Rectangle
                | Ellipse
                | Fill
                | Select
                | Lasso
                | Picker
                | Object
                | Preset(_)
        ) {
            if self.drawing_editor().session.floating().is_some()
                && let Err(error) = self.drawing_editor().commit_transform()
            {
                self.notice = error.into();
                return;
            }
            if self
                .drawing_editor()
                .session
                .liquify_draft()
                .is_some_and(|d| !d.is_modified())
            {
                self.drawing_editor().session.cancel_liquify();
            }
        }
        match command {
            Preset(index) => self.select_brush(index),
            Swatch(index) => {
                let rgb = self.color.palette[index];
                self.drawing_editor().session.brush.ink[..3].copy_from_slice(&rgb);
            }
            Opacity(value) => self.drawing_editor().session.brush.opacity = value,
            Smoothing(value) => self.drawing_editor().session.brush.smoothing = value,
            PreviousBrush => {
                if let Some(index) = self.brushes.shelf.previous_brush() {
                    self.select_brush(index);
                } else {
                    self.notice = "Choose a second brush to switch back".into();
                }
            }
            Swap => {
                let mut secondary = self.color.secondary;
                std::mem::swap(&mut secondary, &mut self.drawing_editor().session.brush.ink);
                self.color.secondary = secondary;
                self.drawing_editor().session.secondary_ink = secondary;
            }
            Object => {
                let ed = self.drawing_editor();
                if ed.session.current_layer().image().is_some() {
                    if ed.session.tool == Tool::Object {
                        let focused = !ed.image_focused();
                        ed.focus_image(focused);
                    } else {
                        ed.session.tool = Tool::Object;
                        ed.focus_image(true);
                    }
                } else {
                    ed.clear_image_focus();
                    ed.session.tool = Tool::Object;
                }
            }
            StylePath => {
                if let Err(error) = self.drawing_editor().session.adjust_path(None) {
                    self.notice = error.into();
                }
            }
            SmoothPath => {
                if let Err(error) = self.drawing_editor().session.smooth_selected_path() {
                    self.notice = error.into();
                }
            }
            ThickenPath => {
                if let Err(error) = self.drawing_editor().session.scale_selected_path_width(1.2) {
                    self.notice = error.into();
                }
            }
            ThinPath => {
                if let Err(error) = self
                    .drawing_editor()
                    .session
                    .scale_selected_path_width(1. / 1.2)
                {
                    self.notice = error.into();
                }
            }
            SelectOpaque => match self.drawing_editor().session.select_opaque() {
                Ok(()) => {
                    self.drawing_editor().session.tool = Tool::Brush;
                    self.notice = "Selected opaque pixels in the frame".into();
                }
                Err(e) => self.notice = e.into(),
            },
            Transform => {
                let ed = self.drawing_editor();
                if let Some(floating) = ed.session.floating() {
                    if floating.mode == TransformMode::Move {
                        if let Err(error) = ed.session.begin_transform() {
                            self.notice = error.into();
                        }
                    } else if let Err(error) = ed.commit_transform() {
                        self.notice = error.into();
                    }
                } else if ed.session.current_layer().image().is_some() {
                    ed.session.tool = Tool::Object;
                    ed.focus_image(true);
                } else if let Err(error) = ed.session.begin_transform() {
                    self.notice = error.into();
                }
            }
            Deselect => {
                let ed = self.drawing_editor();
                if ed.session.floating().is_some() {
                    if let Err(error) = ed.commit_transform() {
                        self.notice = error.into();
                    }
                } else {
                    ed.session.set_selection("Deselect", None);
                }
            }
            Clear => {
                let s = &mut self.drawing_editor().session;
                if s.has_draft() {
                    self.notice = "Apply or cancel the active adjustment first".into();
                    return;
                }
                let layer = s.current_layer();
                if layer.is_folder() {
                    self.notice = "Select a layer inside the folder to clear".into();
                } else if s.document.is_layer_locked(layer) {
                    self.notice = "Unlock the layer first".into();
                } else if layer.image().is_some() {
                    self.notice = "Rasterize the image before clearing pixels".into();
                } else if layer.is_vector() {
                    if let Err(error) = s.remove_path() {
                        self.notice = error.into();
                    }
                } else if layer.alpha_locked {
                    self.notice = "Unlock transparency before clearing".into();
                } else {
                    s.clear_pixels();
                    if self.is_practicing()
                        && let Some(p) = self.training.practice.as_mut()
                    {
                        p.sheet_dark_pct = None;
                    }
                }
            }
            Stabilize => {
                let label = {
                    let s = &mut self.drawing_editor().session;
                    s.brush.cycle_stabilization();
                    s.brush.stabilization_label()
                };
                self.notice = label;
            }
            ResetSize => {
                let active_brush = self.brushes.shelf.active().brush;
                let s = &mut self.drawing_editor().session;
                if s.liquify_draft().is_some() {
                    s.reset_liquify_diameter();
                } else {
                    let default_size = s.default_tool_diameter(&active_brush);
                    s.set_tool_diameter(default_size);
                }
                self.brushes.size_preview = true;
            }
            Smaller | Larger => {
                let s = &mut self.drawing_editor().session;
                if let Some(liquify) = s.liquify_draft_mut() {
                    liquify.step_diameter(command == Larger);
                    let diameter = liquify.diameter;
                    s.tool_prefs.liquify.diameter = diameter;
                } else {
                    s.step_tool_diameter(command == Larger);
                }
                self.brushes.size_preview = true;
            }
            FillSource => self.drawing_editor().session.cycle_fill_source(),
            Brush => self.drawing_editor().session.tool = Tool::Brush,
            Eraser => self.drawing_editor().session.tool = Tool::Eraser,
            Hand | HoldPan => self.drawing_editor().session.tool = Tool::Hand,
            Picker | HoldPick => self.drawing_editor().session.tool = Tool::Picker,
            Rotate | HoldRotate => self.drawing_editor().session.tool = Tool::Rotate,
            HoldZoom => self.drawing_editor().session.tool = Tool::Zoom,
            Line => self.drawing_editor().session.tool = Tool::Line,
            Rectangle => self.drawing_editor().session.tool = Tool::Rectangle,
            Ellipse => self.drawing_editor().session.tool = Tool::Ellipse,
            Fill => self.drawing_editor().session.tool = Tool::Fill,
            Select => self.drawing_editor().session.tool = Tool::Select,
            Lasso => self.drawing_editor().session.tool = Tool::Lasso,
            _ => unreachable!("all commands are handled across dispatch helpers"),
        }
    }
}
