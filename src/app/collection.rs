//! Navigation state belongs to the window. Only the catalog survives a restart.
use std::io;

use crate::workspace::{Catalog, Location, ProjectPreview, Purpose, Request, SaveMode};

use super::{App, Intent, Library, Overlay, Page, preferences::Startup};

#[derive(Default)]
pub(super) struct Collection {
    pub catalog: Catalog,
    pub folder: Option<String>,
    pub hidden: bool,
    pub extra_pages: usize,
    pub starting: bool,
    pub writes: usize,
    pub ready: bool,
}

impl Collection {
    pub fn reset_view(&mut self) {
        self.hidden = false;
        self.extra_pages = 0;
        self.folder = None;
    }
}

impl App {
    pub(super) fn catalog_loaded(&mut self, result: io::Result<Catalog>) {
        let starting = self.collection.starting;
        self.collection.starting = false;
        match result {
            Ok(mut catalog) => {
                let early_sizes = std::mem::take(&mut self.collection.catalog.recent_sizes);
                for size in early_sizes.iter().rev() {
                    catalog.record_size(*size);
                }
                self.collection.catalog = catalog;
                self.collection.ready = true;
                if !early_sizes.is_empty() {
                    self.store_catalog();
                }
            }
            Err(_) => self.notice = "Home library unavailable. Use Files to open a project.".into(),
        }
        // Startup I/O must never replace an action taken while the worker loaded.
        if !starting
            || self.page != Page::Home
            || self.io.pending.is_some()
            || !matches!(self.overlay, Overlay::None)
            || self.dirty()
        {
            return;
        }
        match self.display.current.startup {
            Startup::Home => {}
            Startup::Canvas => self.page = Page::Canvas,
            Startup::Recent => {
                if let Some(entry) = self.collection.catalog.entries.iter().find(|e| !e.hidden) {
                    self.open_project(entry.location.clone());
                }
            }
        }
    }

    fn store_catalog(&mut self) {
        if !self.collection.ready {
            return;
        }
        if self.io.jobs.as_ref().is_some_and(|tx| {
            tx.send(Request::WriteCatalog(
                self.collection.catalog.encode(),
                self.collection.catalog.encode_sizes(),
            ))
            .is_ok()
        }) {
            self.collection.writes += 1;
        } else {
            self.notice = "Home changes apply this session only".into();
        }
    }

    pub(super) fn remember(&mut self, location: &Location, old: Option<&Location>) {
        if matches!(location, Location::Disk(_)) {
            return;
        }
        self.collection.catalog.visit(location, old);
        self.store_catalog();
    }

    pub(super) fn record_canvas_size(&mut self, size: (u32, u32)) {
        self.collection.catalog.record_size(size);
        self.store_catalog();
    }

    pub(super) fn remember_preview(
        &mut self,
        location: &Location,
        preview: Option<ProjectPreview>,
    ) {
        if matches!(location, Location::Disk(_)) {
            return;
        }
        self.collection.catalog.visit(location, None);
        if let Some(preview) = preview
            && let Some(entry) = self
                .collection
                .catalog
                .entries
                .iter_mut()
                .find(|entry| entry.location.same_file(location) && !entry.hidden)
        {
            let size = preview.size;
            entry.preview = Some(preview);
            self.collection.catalog.record_size(size);
        }
        self.store_catalog();
    }

    pub(super) fn confirm_removal(&mut self) {
        if self.io.pending.is_some() {
            return;
        }
        match &self.overlay {
            Overlay::RemoveProject(Some(location)) => {
                self.submit(Request::DeleteProject(location.clone()));
            }
            Overlay::RemoveProject(None) => {
                for entry in &mut self.collection.catalog.entries {
                    entry.hidden = true;
                    entry.preview = None;
                }
                self.collection.reset_view();
                self.io.home_preview = false;
                self.overlay = Overlay::None;
                self.store_catalog();
            }
            _ => {}
        }
    }

    pub(super) fn project_deleted(&mut self, location: &Location) {
        self.collection
            .catalog
            .entries
            .retain(|e| !e.location.same_file(location));
        if self
            .io
            .target
            .as_ref()
            .is_some_and(|target| target.same_file(location))
        {
            // Keep the open drawing recoverable. Even revision zero now needs
            // a save, and Ctrl+S must never recreate a deleted project silently.
            self.io.target = None;
            self.io.saved_revision = None;
            self.io.home_preview = false;
            self.notice = "File deleted. The open canvas is now unsaved.".into();
        }
        if matches!(self.overlay, Overlay::RemoveProject(_)) {
            self.overlay = Overlay::None;
        }
        self.store_catalog();
    }

    pub(super) fn toggle_hidden(&mut self, location: &Location) {
        if let Some(entry) = self
            .collection
            .catalog
            .entries
            .iter_mut()
            .find(|e| &e.location == location)
        {
            entry.hidden = !entry.hidden;
            if entry.hidden {
                entry.preview = None;
            }
            self.io.home_preview = false;
            self.store_catalog();
        }
    }

    pub(super) fn open_project(&mut self, location: Location) {
        if self.io.pending.is_some() {
            return;
        }
        if self
            .io
            .target
            .as_ref()
            .is_some_and(|t| t.same_file(&location))
        {
            self.page = Page::Canvas;
            return;
        }
        if let Location::Named {
            folder,
            name,
            private,
            template,
        } = location
        {
            self.io.library = Library {
                folder,
                name,
                private,
                template,
            };
            self.request(Intent::LoadNamed);
        } else {
            self.request(Intent::Open);
        }
    }

    pub(super) fn prepare_library(&mut self) {
        self.io.destinations.folders = None;
        self.io.library = Library::default();
        if let Some((folder, private)) = &self.collection.catalog.last_folder {
            self.io.library.folder = folder.clone();
            self.io.library.private = *private;
        }
        if self.is_private() {
            self.io.library.private = true;
        }
        if let Some(Location::Named {
            folder,
            name,
            private,
            ..
        }) = &self.io.target
        {
            self.io.library.folder = folder.clone();
            self.io.library.name = name.clone();
            self.io.library.private = *private;
        }
    }

    pub(super) fn edit_project(&mut self, source: Option<Location>) {
        if self.io.pending.is_some() || self.editor.busy() {
            return;
        }
        self.notice.clear();
        if matches!(source, Some(Location::Disk(_))) {
            self.browse(Purpose::SaveProject);
            return;
        }
        self.prepare_library();
        match &source {
            Some(Location::Named {
                folder,
                name,
                private,
                ..
            }) => {
                self.io.library.folder = folder.clone();
                self.io.library.name = name.clone();
                self.io.library.private = *private;
            }
            _ => {
                if source.is_some() || self.collection.catalog.last_folder.is_none() {
                    self.io.library.private = self.is_private() && source.is_none();
                }
                self.io.library.name = if self.io.target == source {
                    self.editor.session.document.name.clone()
                } else {
                    String::new()
                };
            }
        }
        self.overlay = Overlay::Project(source);
    }

    pub(super) fn apply_project(&mut self) {
        let Overlay::Project(source) = &self.overlay else {
            return;
        };
        if self.io.pending.is_some() {
            return;
        }
        let lib = &self.io.library;
        let to = match Location::named(&lib.folder, &lib.name, lib.private, false) {
            Ok(target) => target,
            Err(msg) => {
                self.notice = msg.into();
                return;
            }
        };
        if let Some(from) = source {
            if from == &to {
                self.overlay = Overlay::None;
                return;
            }
            self.submit(Request::Relocate(from.clone(), to));
        } else {
            self.save_to(to, SaveMode::Create);
        }
    }

    pub(super) fn relocated(&mut self, from: Location, to: Location) {
        if self
            .io
            .target
            .as_ref()
            .is_some_and(|loc| loc.same_file(&from))
        {
            self.io.target = Some(to.clone());
            if let Location::Named { name, .. } = &to {
                self.editor.session.document.name = name.clone();
            }
        }
        self.remember(&to, Some(&from));
        self.collection.folder = None;
        if matches!(self.overlay, Overlay::Project(_)) {
            self.overlay = Overlay::None;
        }
        if self.notice.is_empty() {
            self.notice = "Project updated".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use xilem::tokio::sync::mpsc::unbounded_channel;

    use crate::config::Command;

    use super::*;

    #[test]
    fn startup_respects_explicit_navigation_and_hidden_work() {
        let mut app = App::launch();
        app.display_loaded(Ok("Slate Dark false true true".into()));
        app.catalog_loaded(Ok(Catalog::default()));
        assert_eq!(app.page, Page::Home);
        assert!(app.activity.year > 0);

        let mut app = App::launch();
        app.display.current.startup = Startup::Canvas;
        app.catalog_loaded(Ok(Catalog::default()));
        assert_eq!(app.page, Page::Canvas);

        let mut app = App::launch();
        let (tx, mut rx) = unbounded_channel();
        app.io.jobs = Some(tx);
        app.display.current.startup = Startup::Recent;
        let mut catalog = Catalog::default();
        catalog.visit(&Location::Quick, None);
        catalog.visit(
            &Location::named("Art", "Hidden", false, false).unwrap(),
            None,
        );
        catalog.entries[0].hidden = true;
        app.catalog_loaded(Ok(catalog));
        assert!(matches!(rx.try_recv(), Ok(Request::Open(Location::Quick))));

        let mut app = App::launch();
        app.display.current.startup = Startup::Canvas;
        app.dispatch(Command::Settings);
        app.catalog_loaded(Ok(Catalog::default()));
        assert_eq!(app.page, Page::Settings);
    }

    #[test]
    fn moving_the_active_draft_keeps_undo_and_updates_the_next_save() {
        let mut app = App::new();
        app.dispatch(Command::NewLayer);
        let old = Location::Quick;
        let new = Location::named("Ink", "Scale", false, false).unwrap();
        app.io.target = Some(old.clone());
        app.relocated(old, new.clone());
        assert!(app.dirty());
        assert_eq!(app.editor.session.document.name, "Scale");
        assert_eq!(app.io.target, Some(new));
        app.dispatch(Command::Undo);
        assert!(!app.dirty());
        app.io.target = None;
        app.dispatch(Command::Library);
        assert_eq!(app.io.library.folder, "Ink");
    }
}
