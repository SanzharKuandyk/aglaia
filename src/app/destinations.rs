//! Library folder names and operating-system paths have different rules.
//! Keep the last PC directory in memory only. Reading Home must never probe
//! removable drives or reveal a filename selected in the system picker.

use std::path::{Path, PathBuf};

use crate::workspace::{Location, Picker, Purpose, Request, SaveMode};

use super::{App, Intent, Overlay};

#[derive(Default)]
pub(super) struct Destinations {
    pub folders: Option<Vec<String>>,
    pub open: Option<PathBuf>,
    directory: Option<PathBuf>,
}

impl App {
    pub(super) fn suggested_path(&self, purpose: Purpose) -> PathBuf {
        let current = match &self.io.target {
            Some(Location::Disk(path)) => Some(path),
            _ => None,
        };
        let folder = self
            .io
            .destinations
            .directory
            .as_deref()
            .or_else(|| current.and_then(|file| file.parent()))
            .unwrap_or(Path::new(""));
        let name = match purpose {
            Purpose::OpenProject | Purpose::ReferencePng => return folder.to_owned(),
            Purpose::SaveProject
                if matches!(self.overlay, Overlay::Project(_) | Overlay::Library)
                    && !self.io.library.name.trim().is_empty() =>
            {
                self.io.library.name.trim()
            }
            _ => &self.editor.session.document.name,
        };
        let name = name.replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "_");
        folder.join(format!("{name}.{}", purpose.extension()))
    }

    pub(super) fn browse(&mut self, purpose: Purpose) {
        if self.io.pending.is_some() || self.editor.busy() {
            return;
        }
        let initial = if matches!(purpose, Purpose::ExportPng | Purpose::ExportPsd)
            && !self.io.export_path.trim().is_empty()
        {
            PathBuf::from(self.io.export_path.trim())
        } else {
            self.suggested_path(purpose)
        };
        self.notice.clear();
        self.submit(Request::Browse(Picker::new(purpose, initial)));
    }

    pub(super) fn picked(&mut self, purpose: Purpose, result: Result<Option<PathBuf>, String>) {
        let path = match result {
            Ok(Some(path)) if purpose.accepts(&path) => path,
            Ok(Some(_)) => {
                self.notice = format!("Choose a .{} file", purpose.extension());
                return;
            }
            Ok(None) => return,
            Err(error) => {
                self.notice = error;
                return;
            }
        };
        self.io.destinations.directory = path.parent().map(Path::to_owned);
        match purpose {
            Purpose::OpenProject => {
                self.io.destinations.open = Some(path);
                self.request(Intent::LoadDisk);
            }
            Purpose::SaveProject => {
                let target = Location::Disk(path);
                let current = self
                    .io
                    .target
                    .as_ref()
                    .is_some_and(|t| t.same_file(&target));
                self.save_to(
                    target,
                    if current {
                        SaveMode::Replace
                    } else {
                        SaveMode::Create
                    },
                );
            }
            Purpose::ExportPng | Purpose::ExportPsd => {
                self.io.export_path = path.to_string_lossy().into_owned();
                if let Some(fmt) = crate::workspace::ExportFormat::from_path(&path) {
                    self.io.export_format = fmt;
                }
            }
            Purpose::ReferencePng => self.reference.path = path.to_string_lossy().into_owned(),
        }
    }

    pub(super) fn list_folders(&mut self) {
        if self.io.pending.is_none() {
            self.notice.clear();
            self.submit(Request::ListFolders(self.io.library.private));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{env, path::PathBuf};

    use xilem::tokio::sync::mpsc::unbounded_channel;

    use crate::{
        app::{App, Intent, Overlay},
        config::Command,
        workspace::{Location, Purpose, Reply, Request, SaveMode},
    };

    #[test]
    fn disk_save_and_open_keep_paths_out_of_the_library() {
        let mut app = App::new();
        let (tx, mut rx) = unbounded_channel();
        app.io.jobs = Some(tx);
        app.dispatch(Command::Save);
        assert!(matches!(app.overlay, Overlay::Project(None)));
        let path = env::temp_dir().join("Painting.insomnia");
        app.picked(Purpose::SaveProject, Ok(Some(path.clone())));
        let Request::Save {
            location,
            mode: SaveMode::Create,
            revision,
            doc,
        } = rx.try_recv().unwrap()
        else {
            panic!()
        };
        assert_eq!(location, Location::Disk(path.clone()));
        assert_eq!(doc.name, "Painting");
        app.receive(Reply::Saved(revision, location, None));
        assert!(app.collection.catalog.entries.is_empty());
        assert_eq!(
            app.suggested_path(Purpose::ExportPng),
            path.with_extension("png")
        );
        app.dispatch(Command::NewLayer);
        app.dispatch(Command::Save);
        assert!(
            matches!(rx.try_recv(), Ok(Request::Save { mode: SaveMode::Replace, location: Location::Disk(p), .. }) if p == path)
        );
        app.receive(Reply::Failed("Disk full".into()));
        assert!(app.dirty());
        app.picked(Purpose::OpenProject, Ok(Some(path)));
        assert!(matches!(app.overlay, Overlay::Confirm(Intent::LoadDisk)));
        assert!(rx.try_recv().is_err());
        app.proceed(Intent::LoadDisk);
        assert!(matches!(
            rx.try_recv(),
            Ok(Request::Open(Location::Disk(_)))
        ));
    }

    #[test]
    fn cancelling_or_selecting_the_wrong_type_keeps_export_path() {
        let mut app = App::new();
        app.io.export_path = "Painting.png".into();
        for choice in [
            None,
            Some(PathBuf::from("draft.insomnia")),
            Some(env::temp_dir().join("bad.exe")),
        ] {
            app.picked(Purpose::ExportPng, Ok(choice));
            assert_eq!(app.io.export_path, "Painting.png");
        }
    }
}
