use std::{io::ErrorKind, path::PathBuf};

use crate::{
    config::EditorConfig,
    document::{MAX_USED_COLORS, Resolution},
    workspace::export,
};

use super::{
    App, Command, Document, EditorScreen, Intent, Keymap, Library, Location, Overlay, Page, Reply,
    Request, SaveMode, Shelf,
};

impl App {
    pub(super) fn submit(&mut self, job: Request) {
        let command = match job {
            Request::Browse(_) | Request::ListFolders(_) => Command::Library,
            Request::PasteLayer => Command::PasteLayer,
            Request::Rasterize(_) => Command::Rasterize,
            Request::PasteReference | Request::Reference(_) => Command::Reference,
            Request::Fill(_) => Command::Fill,
            Request::Relocate(..) | Request::DeleteProject(_) => Command::Save,
            Request::WriteCatalog(..)
            | Request::WriteLayouts(_)
            | Request::WriteDisplay(_)
            | Request::WriteTools(_)
            | Request::WriteTablet(_)
            | Request::WriteActivity(_)
            | Request::SaveTrainingSession(..)
            | Request::DeleteTrainingSession(_)
            | Request::LoadTrainingSessionThumbs(_)
            | Request::WriteBrushes(_)
            | Request::WriteKeys(_) => {
                unreachable!("preferences have an independent completion")
            }
            Request::Export { .. } => Command::Export,
            Request::Open(_) => Command::Open,
            Request::Save { .. } => Command::Save,
            Request::CheckUpdate { .. } | Request::DownloadUpdate(_) => {
                unreachable!("updates have an independent completion")
            }
        };
        if self.io.pending.is_some() {
            self.notice = "Wait for the pending operation".into();
            return;
        }
        if self.io.jobs.as_ref().is_some_and(|tx| tx.send(job).is_ok()) {
            self.io.pending = Some(command);
            self.io.pending_target = Some(self.current_target());
        } else {
            self.notice = "Draft worker unavailable".into()
        }
    }

    pub(super) fn current_target(&self) -> super::state::PendingTarget {
        if self.is_practicing() {
            super::state::PendingTarget::Practice(self.training.sheet_generation)
        } else {
            super::state::PendingTarget::Canvas(self.io.generation)
        }
    }

    pub(super) fn save(&mut self, mode: SaveMode) {
        self.save_to(self.io.target.clone().unwrap_or(Location::Quick), mode);
    }

    pub(super) fn save_to(&mut self, location: Location, mode: SaveMode) {
        let mut doc = self.editor.session.snapshot();
        if let Some(name) = location.title() {
            doc.name = name.to_owned();
        }
        self.submit(Request::Save {
            doc,
            location,
            revision: self.editor.session.revision(),
            mode,
        });
    }

    pub(super) fn install(&mut self, doc: Document, target: Option<Location>) {
        self.page = Page::Canvas;
        let brush = self.editor.session.brush;
        let eraser = self.editor.session.eraser_override_px;
        // Replacing a page doesn't resize the window or re-fire the layout observer.
        let size = self.editor.canvas.viewport.view_rect().size();
        self.reference = Default::default();
        self.layer_ui.close_blend();
        self.layer_ui.last_click = None;
        self.color.hex_edit = None;
        self.color.hex_error = false;
        self.io.generation += 1;
        self.editor = EditorScreen::new(doc);
        self.editor.session.configure(self.config);
        self.editor.canvas.resize(size);
        self.editor.session.brush = brush;
        self.editor.session.eraser_override_px = eraser;
        self.color.used_colors = self
            .editor
            .session
            .document
            .extract_project_colors(MAX_USED_COLORS);
        self.color.active_set = self
            .editor
            .session
            .document
            .color_sets
            .first()
            .map(|set| set.id);
        self.color.prune_swatch = false;
        self.color.new_set_name.clear();
        self.io.saved_revision = Some(0);
        self.io.private_origin = false;
        self.io.target = target;
        self.io.home_preview = false;
        self.overlay = Overlay::None;
        self.notice.clear();
    }

    pub(super) fn receive(&mut self, reply: Reply) {
        self.mark_chrome_dirty();
        let saving_sheet = self.io.pending == Some(Command::Training);
        let mut reply_target = None;
        if !matches!(
            reply,
            Reply::CatalogLoaded(_)
                | Reply::CatalogWritten(_)
                | Reply::EditorSettings(_)
                | Reply::DisplayLoaded(_)
                | Reply::DisplayWritten(_)
                | Reply::ToolsLoaded(_)
                | Reply::ToolsWritten(_)
                | Reply::LayoutsLoaded(_)
                | Reply::LayoutsWritten(_)
                | Reply::TabletLoaded(_)
                | Reply::TabletWritten(_)
                | Reply::ActivityLoaded(_)
                | Reply::ActivityWritten(_)
                | Reply::TrainingSessionsLoaded(_)
                | Reply::TrainingSessionThumbsLoaded(_)
                | Reply::TrainingSessionSaved { .. }
                | Reply::TrainingSessionDeleted { .. }
                | Reply::BrushesLoaded(_)
                | Reply::BrushesWritten(_)
                | Reply::KeysLoaded(_)
                | Reply::KeysWritten(_)
                | Reply::UpdateChecked { .. }
                | Reply::UpdateDownloaded(_)
        ) {
            self.io.pending = None;
            reply_target = self.io.pending_target.take();
        }
        match reply {
            Reply::Picked(purpose, result) => self.picked(purpose, result),
            Reply::Folders(result) => match result {
                Ok(names) => {
                    self.io.destinations.folders = Some(names);
                    self.notice.clear();
                }
                Err(_) => self.notice = "Could not read library folders".into(),
            },
            Reply::CatalogLoaded(result) => self.catalog_loaded(result),
            Reply::CatalogWritten(result) => {
                self.collection.writes = self.collection.writes.saturating_sub(1);
                if result.is_err() {
                    self.notice = "Home changes could not be saved".into();
                }
            }
            Reply::DeletedProject(location) => self.project_deleted(&location),
            Reply::Relocated(from, to) => self.relocated(from, to),
            Reply::DisplayLoaded(result) => self.display_loaded(result),
            Reply::DisplayWritten(result) => self.display_written(result),
            Reply::EditorSettings(result) => match result {
                Ok(text) => match EditorConfig::parse(&text) {
                    Some(config) => {
                        self.config = config;
                        self.editor.session.configure(config);
                        if let Some(practice) = &mut self.training.practice {
                            practice.editor.session.configure(config);
                        }
                    }
                    None => self.notice = "Invalid editor.txt. Using default settings.".into(),
                },
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(_) => self.notice = "Could not read editor.txt".into(),
            },
            Reply::LayoutsLoaded(result) => self.layouts_loaded(result),
            Reply::LayoutsWritten(result) => {
                self.layouts.pending = self.layouts.pending.saturating_sub(1);
                if result.is_err() {
                    self.notice = "Layout applied for this session only".into();
                }
            }
            Reply::TabletLoaded(text) => self.pen.load(&text),
            Reply::TabletWritten(result) => {
                if result.is_err() {
                    self.notice = "Pen settings available this session only".into()
                }
            }
            Reply::ActivityLoaded(result) => self.activity_loaded(result),
            Reply::ActivityWritten(result) => self.activity_written(result),
            Reply::TrainingSessionsLoaded(result) => match result {
                Ok(mut loaded) => {
                    for local in &self.training.sessions {
                        loaded.retain(|r| r.id != local.id);
                    }
                    self.training.sessions.extend(loaded);
                    if self.page == Page::Training
                        && self.training.practice.is_none()
                        && self.training.hub_tab == super::training::HubTab::Sessions
                    {
                        self.training.thumbs_requested = false;
                        self.request_training_thumbs();
                    }
                }
                Err(_) => self.notice = crate::text::training::NOTICE_SESSIONS_LOAD_FAILED.into(),
            },
            Reply::TrainingSessionThumbsLoaded(entries) => {
                // Ignore stale results if user already left the Sessions tab.
                if self.page == Page::Training
                    && self.training.practice.is_none()
                    && self.training.hub_tab == super::training::HubTab::Sessions
                {
                    for (id, thumbs) in entries {
                        let map = self.training.session_thumbs.entry(id).or_default();
                        for (idx, thumb) in thumbs {
                            map.insert(idx, thumb);
                        }
                    }
                }
            }
            Reply::TrainingSessionSaved { id, result } => {
                if result.is_err() {
                    self.training.remove_session(&id);
                    if let Some(p) = &mut self.training.practice
                        && p.saved_session_id.as_deref() == Some(id.as_str())
                    {
                        p.saved_session_id = None;
                    }
                    self.notice = crate::text::training::NOTICE_SESSION_FAILED.into();
                }
            }
            Reply::TrainingSessionDeleted { id, result } => {
                if result.is_err() {
                    self.notice = crate::text::training::NOTICE_SESSION_FAILED.into();
                    if self.training.deleting_id.as_deref() == Some(id.as_str()) {
                        self.training.deleting_id = None;
                    }
                } else {
                    self.training.remove_session(&id);
                }
            }
            Reply::BrushesLoaded(result) => match result {
                Ok(text) => {
                    if let Some(shelf) = Shelf::decode(&text) {
                        self.brushes.shelf.install_library(shelf);
                    } else {
                        self.notice = "Invalid brush file. Saving disabled to preserve it.".into()
                    }
                }
                Err(e) if e.kind() == ErrorKind::NotFound => self.brushes.shelf.loaded = true,
                Err(_) => self.notice = "Cannot read brush library".into(),
            },
            Reply::ToolsLoaded(result) => {
                let text = match result {
                    Ok(text) => Some(text),
                    Err(e) if e.kind() == ErrorKind::NotFound => Some(String::new()),
                    Err(_) => None,
                };
                let session = &mut self.editor.session;
                self.brushes.saved_tools = text.filter(|text| {
                    self.brushes.shelf.loaded
                        && self
                            .brushes
                            .shelf
                            .restore_tools(
                                text,
                                &mut session.brush,
                                &mut session.eraser_override_px,
                            )
                            .is_some()
                });
                self.brushes.previews.prepare(&self.brushes.shelf);
                if self.brushes.saved_tools.is_none() {
                    self.notice = "Saved tool adjustments could not be loaded".into();
                }
            }
            Reply::ToolsWritten(result) => {
                if result.is_err() {
                    self.notice = "Could not save tool adjustments".into();
                }
                self.flush_activity(true);
            }
            Reply::BrushesWritten(result) => {
                self.brushes.writing = false;
                if result.is_err() {
                    self.notice = "Brush available this session only".into()
                }
            }
            Reply::Pasted(result) => {
                if reply_target.is_some_and(|t| t != self.current_target()) {
                    return;
                }
                let editor = self.drawing_editor();
                editor.clear_image_focus();
                self.notice = match result
                    .and_then(|image| editor.session.paste_image(image).map_err(String::from))
                {
                    Ok(()) => String::new(),
                    Err(message) => message,
                };
            }
            Reply::Rasterized(result) => {
                if reply_target.is_some_and(|t| t != self.current_target()) {
                    return;
                }
                let editor = self.drawing_editor();
                editor.clear_image_focus();
                if let Err(error) = result.and_then(|tiles| editor.session.install_raster(tiles)) {
                    self.notice = error.into();
                }
            }
            Reply::Reference(result) => match result {
                Ok(image) => {
                    self.reference.install(image);
                    self.viewport.focus_mode = false;
                    if matches!(self.overlay, Overlay::Reference) {
                        self.overlay = Overlay::None
                    }
                    self.notice.clear();
                }
                Err(msg) => self.notice = msg,
            },
            Reply::Filled(result) => {
                if reply_target.is_some_and(|t| t != self.current_target()) {
                    return;
                }
                match result {
                    Ok(fill) => {
                        let practice = self.is_practicing();
                        let editor = self.drawing_editor();
                        let before = editor.session.revision();
                        editor.session.install_fill(fill);
                        if editor.session.revision() != before {
                            if practice && let Some(p) = self.training.practice.as_mut() {
                                p.marks = p.marks.saturating_add(1);
                            }
                            self.count_mark(practice)
                        }
                        self.notice.clear()
                    }
                    Err(msg) => self.notice = msg.into(),
                }
            }
            Reply::KeysLoaded(data) => {
                self.shortcuts.loading = false;
                let profile = match data {
                    Ok(text) => Keymap::decode(&text),
                    Err(error) if error.kind() == ErrorKind::NotFound => Some(Keymap::default()),
                    Err(_) => None,
                };
                if let Some(keys) = profile {
                    self.shortcuts.map = keys;
                    self.shortcuts.file_ready = true;
                } else {
                    self.notice = "Invalid shortcuts. Changes apply this session only.".into()
                }
            }
            Reply::KeysWritten(result) => {
                self.shortcuts.writes = self.shortcuts.writes.saturating_sub(1);
                if result.is_err() {
                    self.notice = "Could not save shortcuts".into()
                }
            }
            Reply::Exported => {
                self.notice = "PNG exported".into();
                self.io.export_path.clear();
                if matches!(self.overlay, Overlay::Export) {
                    self.overlay = Overlay::None;
                }
            }
            Reply::Failed(msg) => self.notice = msg,
            Reply::Opened(mut doc, location, preview) => {
                if location.template() {
                    doc.name = "Untitled".into();
                    self.install(doc, None);
                    self.io.private_origin = location.private();
                } else {
                    // A filesystem rename leaves the original embedded title intact.
                    if let Some(name) = location.title() {
                        doc.name = name.to_owned();
                    }
                    self.install(doc, Some(location.clone()));
                    self.remember_preview(&location, preview);
                }
            }
            Reply::Saved(revision, _, _) if saving_sheet => {
                if reply_target.is_some_and(|t| t != self.current_target()) {
                    return;
                }
                if let Some(p) = &mut self.training.practice {
                    p.saved = Some(revision);
                }
                if matches!(self.overlay, Overlay::SavePractice) {
                    self.overlay = Overlay::None
                }
                self.notice = crate::text::training::NOTICE_SAVED.into();
            }
            Reply::Saved(_, location, _) if location.template() => {
                self.notice = "Template saved. The current project is unchanged.".into()
            }
            Reply::Saved(revision, location, preview) => {
                if reply_target
                    .is_some_and(|t| t != super::state::PendingTarget::Canvas(self.io.generation))
                {
                    return;
                }
                self.io.saved_revision = Some(revision);
                if let Some(name) = location.title() {
                    self.editor.session.document.name = name.to_owned();
                    self.io.home_preview = false;
                }
                self.io.private_origin = false;
                self.remember_preview(&location, preview);
                if matches!(self.overlay, Overlay::Project(_) | Overlay::Library) {
                    self.overlay = Overlay::None;
                }
                self.io.target = Some(location);
            }
            Reply::SlotOccupied => {
                if self.editor.busy() || !matches!(self.overlay, Overlay::None) {
                    self.notice = "Draft slot occupied. Save again to confirm.".into();
                } else {
                    self.overlay = Overlay::Confirm(Intent::Overwrite)
                }
            }
            Reply::UpdateChecked { silent, result } => self.update_checked(silent, result),
            Reply::UpdateDownloaded(result) => self.update_downloaded(result),
        }
    }

    pub(super) fn request(&mut self, intent: Intent) {
        self.collection.starting = false;
        let exiting = matches!(intent, Intent::Close | Intent::InstallUpdate);
        if self.io.pending.is_some()
            || ((self.brushes.writing
                || self.shortcuts.writes > 0
                || self.collection.writes > 0
                || self.display.writing
                || self.layouts.pending > 0)
                && exiting)
        {
            self.notice = "Wait for draft I/O to finish".into();
            return;
        }
        self.notice.clear();
        if self.dirty()
            || intent == Intent::Overwrite
            || (exiting && self.training.practice.as_ref().is_some_and(|p| p.unsaved()))
        {
            self.overlay = Overlay::Confirm(intent);
        } else {
            self.proceed(intent)
        }
    }

    pub(super) fn proceed(&mut self, intent: Intent) {
        self.overlay = Overlay::None;
        match intent {
            Intent::New => {
                self.form.suggest(&self.collection.catalog.recent_sizes);
                self.overlay = Overlay::New;
            }
            Intent::Preset(width, height) => {
                let doc = Document::new("Untitled".into(), width, height).expect("valid preset");
                self.record_canvas_size((width, height));
                self.install(doc, None);
            }
            Intent::Open => self.submit(Request::Open(Location::Quick)),
            Intent::LoadNamed => self.named_file(false),
            Intent::LoadDisk => {
                if let Some(path) = self.io.destinations.open.take() {
                    self.submit(Request::Open(Location::Disk(path)));
                }
            }
            Intent::Close => {
                self.drawing_editor().cancel();
                self.close_with_tools();
            }
            Intent::InstallUpdate => self.launch_staged_update(),
            Intent::Overwrite => self.save(SaveMode::Replace),
            Intent::PromotePractice => self.promote_practice_to_canvas(),
        }
    }

    // Persist only on confirmed close. A slider drag never queues disk work.
    pub(super) fn close_with_tools(&mut self) {
        if let (Some(previous), Some(jobs)) = (&self.brushes.saved_tools, &self.io.jobs) {
            let session = &self.editor.session;
            let text = self
                .brushes
                .shelf
                .encode_tools(session.brush, session.eraser_override_px);
            if text != *previous && jobs.send(Request::WriteTools(text)).is_ok() {
                self.brushes.saved_tools = None;
                return;
            }
        }
        self.flush_activity(true);
    }

    pub(super) fn export(&mut self) {
        if self.io.pending.is_some() {
            return;
        }
        let path = PathBuf::from(self.io.export_path.trim());
        if let Err(msg) = export::validate(&path) {
            self.notice = msg.into();
            return;
        }
        let doc = self.editor.session.snapshot();
        self.submit(Request::Export {
            doc,
            path,
            transparent: self.io.transparent,
        });
    }

    pub(super) fn named_file(&mut self, save: bool) {
        if self.io.pending.is_some() {
            return;
        }
        let input = &self.io.library;
        match Location::named(&input.folder, &input.name, input.private, input.template) {
            Err(msg) => self.notice = msg.into(),
            Ok(location) => {
                if !save && self.dirty() && matches!(self.overlay, Overlay::Library) {
                    self.overlay = Overlay::Confirm(Intent::LoadNamed);
                    return;
                }
                self.io.library = Library::default();
                self.overlay = Overlay::None;
                self.notice.clear();
                if save {
                    self.save_to(location, SaveMode::Create)
                } else {
                    self.submit(Request::Open(location))
                }
            }
        }
    }

    pub(super) fn create(&mut self) {
        let form = &self.form;
        let resolution = match Resolution::parse(&form.dpi) {
            Ok(resolution) => resolution,
            Err(message) => {
                self.notice = message.into();
                return;
            }
        };
        let doc = Document::new(
            form.name.trim().into(),
            form.width.trim().parse().unwrap_or(0),
            form.height.trim().parse().unwrap_or(0),
        );
        match doc {
            Ok(mut doc) => {
                doc.resolution = resolution;
                self.record_canvas_size((doc.width, doc.height));
                self.install(doc, None);
            }
            Err(msg) => self.notice = msg.into(),
        }
    }
}
