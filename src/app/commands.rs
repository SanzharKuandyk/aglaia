use crate::{
    config::Command,
    document::Blend,
    editor::Tool,
    workspace::{Purpose, Request, SaveMode},
};

use super::FrameForm;
use super::{
    App, Intent, Overlay, Page, QuickKeys as QuickKeysState, widgets::last_canvas_pointer,
};

impl App {
    /// A worker may be preparing a change for the active document. Keep
    /// pointer, keyboard and dock actions from changing its target meanwhile.
    pub(super) fn document_pending(&self) -> bool {
        use Command::{Fill, Open, PasteLayer, Rasterize};
        matches!(self.io.pending, Some(Open | Fill | PasteLayer | Rasterize))
    }

    fn add_layer(&mut self, vector: bool, blend: Blend) {
        let session = &mut self.editor.session;
        match session.create_layer(vector, blend) {
            Ok(()) => {
                if vector {
                    session.selection = None;
                }
                session.tool = Tool::Brush;
            }
            Err(error) => self.notice = error.into(),
        }
    }

    pub(super) fn dispatch(&mut self, command: Command) {
        use Command::*;
        if self.io.pending == Some(Library)
            || self.layer_ui.drag.is_some()
            || self.drawing_editor().busy()
            || self.pen.erasing()
            || !matches!(self.overlay, Overlay::None)
            || self.shortcuts.held.is_some()
            || self.document_pending()
            || (matches!(command, PasteLayer | PasteReference | Rasterize)
                && self.page != Page::Canvas)
        {
            return;
        }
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
                | Library
                | New
                | Open
                | Export
        ) {
            self.layer_ui.brushes_open = false;
        }
        self.collection.starting = false;
        self.pen.cancel_tap();
        self.layer_ui.picking_layer =
            command == PickLayer && !self.layer_ui.picking_layer && self.page != Page::Training;
        self.notice.clear();
        self.shortcuts.prefix.clear();
        if self.page == Page::Training
            && !matches!(command, Home | Training | Canvas | QuickKeys | Settings)
        {
            return self.training_command(command);
        }
        if !matches!(
            command,
            Training | Home | Canvas | QuickKeys | Save | New | Open | Library | Settings
        ) {
            self.page = Page::Canvas;
        }
        let s = &mut self.editor.session;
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
            Preset(index) => self.select_brush(index),
            Swatch(index) => s.brush.ink[..3].copy_from_slice(&self.color.palette[index]),
            Opacity(value) => s.brush.opacity = value,
            Smoothing(value) => s.brush.smoothing = value,
            LayersOnly => {
                self.viewport.layers_only = !self.viewport.layers_only;
                self.viewport.show_inspector = true;
                self.viewport.focus_mode = false;
            }
            LayerAbove | LayerBelow => {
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
            Settings => {
                self.flush_activity(false);
                if self.page != Page::Settings {
                    self.previous_page = self.page;
                }
                self.page = Page::Settings;
            }
            Training => {
                self.page = Page::Training;
                self.io.home_preview = false;
                self.flush_activity(false);
            }
            Home => {
                self.activity.enter_home();
                self.flush_activity(false);
                self.io.home_preview = false;
                self.collection.reset_view();
                self.page = Page::Home
            }
            Canvas => self.page = Page::Canvas,
            Export if self.io.pending.is_none() => {
                self.io.export_path = self
                    .suggested_path(Purpose::ExportPng)
                    .to_string_lossy()
                    .into_owned();
                self.overlay = Overlay::Export;
            }
            Export => {}
            Library if self.io.pending.is_none() => {
                self.prepare_library();
                self.overlay = Overlay::Library;
            }
            Library => {}
            PreviousBrush => {
                if let Some(index) = self.brushes.shelf.previous_brush() {
                    self.select_brush(index)
                } else {
                    self.notice = "Choose a second brush to switch back".into()
                }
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
                self.overlay = Overlay::Studio(s.brush)
            }
            Brushes => {
                self.layer_ui.brushes_open = !self.layer_ui.brushes_open;
                if self.layer_ui.brushes_open {
                    self.brushes.shelf.open();
                    self.brushes.previews.prepare(&self.brushes.shelf);
                }
            }
            Resize => {
                self.frame = FrameForm::from_doc(&s.document);
                self.overlay = Overlay::Resize;
            }
            LayerMenu => self.overlay = Overlay::LayerMenu,
            PasteLayer | PasteReference | Rasterize if self.io.pending.is_some() => {
                self.notice = "Wait for the pending operation".into()
            }
            PasteLayer => self.submit(Request::PasteLayer),
            PasteReference => self.submit(Request::PasteReference),
            Rasterize => match s.prepare_rasterize() {
                Ok(job) => self.submit(Request::Rasterize(job)),
                Err(message) => self.notice = message.into(),
            },
            Object => {
                if self.editor.session.current_layer().image().is_some() {
                    if self.editor.session.tool == Tool::Object {
                        let focused = !self.editor.image_focused();
                        self.editor.focus_image(focused);
                    } else {
                        self.editor.session.tool = Tool::Object;
                        self.editor.focus_image(true);
                    }
                } else {
                    self.editor.clear_image_focus();
                    self.editor.session.tool = Tool::Object;
                }
            }
            StylePath => {
                if let Err(error) = s.adjust_path(None) {
                    self.notice = error.into()
                }
            }
            VectorLayer => self.add_layer(true, Blend::Normal),
            ShadowLayer => self.add_layer(false, Blend::Multiply),
            LightLayer => self.add_layer(false, Blend::Screen),
            CycleBlend => s.set_blend(s.current_layer().blend.next_in_cycle()),
            Lasso => s.tool = Tool::Lasso,
            History => self.overlay = Overlay::Timeline,
            Colors => {
                self.color.store_swatch = false;
                self.overlay = Overlay::Colors
            }
            ToggleReference if self.reference.image.is_some() => {
                self.reference.visible = !self.reference.visible
            }
            Reference | ToggleReference if self.io.pending.is_none() => {
                self.overlay = Overlay::Reference
            }
            Reference | ToggleReference => self.notice = "Wait for the pending operation".into(),
            Swap => std::mem::swap(&mut self.color.secondary, &mut s.brush.ink),
            Mirror => self.editor.canvas.mirrored = !self.editor.canvas.mirrored,
            Straighten => self.editor.canvas.angle = 0.,
            ZoomIn | ZoomOut => {
                let c = &mut self.editor.canvas;
                c.zoom(
                    c.viewport.view_rect().center(),
                    if command == ZoomIn { 1.25 } else { 0.8 },
                );
            }
            Duplicate => {
                if let Err(error) = s.duplicate() {
                    self.notice = error.into()
                }
            }
            Rename => {
                self.layer_ui.rename_text = s
                    .document
                    .layer(s.active())
                    .expect("active layer")
                    .name
                    .clone();
                self.overlay = Overlay::Rename;
            }
            PickLayer => {}
            Rectangle => s.tool = Tool::Rectangle,
            Ellipse => s.tool = Tool::Ellipse,
            SelectOpaque => match s.select_opaque() {
                Ok(()) => {
                    s.tool = Tool::Brush;
                    self.notice = "Selected opaque pixels in the frame".into()
                }
                Err(e) => self.notice = e.into(),
            },
            AlphaLock => match s.toggle_alpha_lock() {
                Ok(()) => {
                    self.notice = if s.current_layer().alpha_locked {
                        "Transparency locked"
                    } else {
                        "Transparency unlocked"
                    }
                    .into()
                }
                Err(e) => self.notice = e.into(),
            },
            Line => s.tool = Tool::Line,
            Rotate | HoldRotate => s.tool = Tool::Rotate,
            HoldPick => s.tool = Tool::Picker,
            HoldZoom => s.tool = Tool::Zoom,
            HoldPan => s.tool = Tool::Hand,
            Select => s.tool = Tool::Select,
            Transform => {
                if self.editor.session.floating().is_some() {
                    if let Err(error) = self.editor.session.commit_transform() {
                        self.notice = error.into();
                    }
                } else if self.editor.session.current_layer().image().is_some() {
                    self.editor.session.tool = Tool::Object;
                    self.editor.focus_image(true);
                } else if let Err(error) = self.editor.session.begin_transform() {
                    self.notice = error.into();
                }
            }
            Deselect => {
                if s.floating().is_some() {
                    if let Err(error) = s.commit_transform() {
                        self.notice = error.into();
                    }
                } else {
                    s.selection = None;
                }
            }
            Clear if s.current_layer().locked => self.notice = "Unlock the layer first".into(),
            Clear if s.current_layer().image().is_some() => {
                self.notice = "Rasterize the image before clearing pixels".into()
            }
            Clear if s.current_layer().is_vector() => {
                if let Err(error) = s.remove_path() {
                    self.notice = error.into()
                }
            }
            Clear if s.current_layer().alpha_locked => {
                self.notice = "Unlock transparency before clearing".into()
            }
            Clear => s.clear_pixels(),
            Fill => s.tool = Tool::Fill,
            Layouts => self.open_layouts(),
            Dock => {
                self.layouts.flipped = !self.layouts.flipped;
                self.viewport.show_inspector = true;
                self.viewport.focus_mode = false
            }
            Panel => {
                self.viewport.show_inspector =
                    self.viewport.focus_mode || !self.viewport.show_inspector;
                self.viewport.focus_mode = false;
            }
            Brush => s.tool = Tool::Brush,
            Eraser => s.tool = Tool::Eraser,
            Hand => s.tool = Tool::Hand,
            Picker => s.tool = Tool::Picker,
            Stabilize => {
                s.brush.cycle_stabilization();
                self.notice = s.brush.stabilization_label();
            }
            ResetSize => {
                s.set_tool_diameter(s.default_tool_diameter(&self.brushes.shelf.active().brush));
                self.brushes.size_preview = true;
            }
            Smaller | Larger => {
                if let Some(liquify) = s.liquify_draft_mut() {
                    liquify.step_diameter(command == Larger);
                } else {
                    s.step_tool_diameter(command == Larger);
                }
                self.brushes.size_preview = true;
            }
            Undo | Redo => self.editor.travel(command == Redo, 1),
            Fit => self.editor.canvas.fit(),
            NewLayer => self.add_layer(false, Blend::Normal),
            FillSource => s.cycle_fill_source(),
            MarkReference => s.toggle_fill_reference(),
            ClipLayer => {
                if let Err(error) = s.toggle_clip() {
                    self.notice = error.into();
                }
            }
            ValueCheck => {
                self.layer_ui.value_check = !self.layer_ui.value_check;
                self.notice = if self.layer_ui.value_check {
                    "Grayscale value check on"
                } else {
                    "Grayscale value check off"
                }
                .into();
            }
            Finish => {
                if self.editor.session.finish_draft().is_some() {
                    self.editor.session.cancel_finish();
                } else {
                    self.layer_ui.close_blend();
                    if let Err(error) = self.editor.session.begin_finish() {
                        self.notice = error.into();
                    }
                }
            }
            Liquify => {
                if self.editor.session.liquify_draft().is_some() {
                    self.editor.session.cancel_liquify();
                } else {
                    self.layer_ui.close_blend();
                    if let Err(error) = self.editor.session.begin_liquify() {
                        self.notice = error.into();
                    }
                }
            }
            LockLayer => s.toggle_lock(),
            Visibility => s.toggle(s.active()),
            Up => s.move_layer(1),
            Down => s.move_layer(-1),
            Delete => {
                if let Err(msg) = s.delete_layer() {
                    self.notice = msg.into()
                }
            }
            New => self.request(Intent::New),
            Open => self.request(Intent::Open),
            Save if self.io.pending.is_some() => {}
            Save if self.io.private_origin => {
                self.prepare_library();
                self.overlay = Overlay::Library
            }
            Save if self.io.target.is_none() => self.edit_project(None),
            Save => self.save(SaveMode::Replace),
            Focus => self.viewport.focus_mode = !self.viewport.focus_mode,
            QuickKeys if self.shortcuts.loading => self.notice = "Loading shortcuts…".into(),
            QuickKeys => self.overlay = Overlay::Keys(QuickKeysState::default()),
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
        }
    }
}
