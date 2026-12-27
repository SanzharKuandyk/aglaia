use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use uuid::Uuid;
use xilem::peniko::ImageData;

use crate::{
    document::{Document, Tile, TileKey},
    editor::{FillJob, FillResult, RasterJob},
};

mod catalog;
mod clipboard;
mod codec;
pub mod export;
mod location;
mod picker;
mod preview;
mod psd;
mod reference;
mod sessions;
pub mod updates;

pub use catalog::Catalog;
pub use export::ExportFormat;
pub use location::Location;
pub use picker::{Picker, Purpose};
pub use preview::ProjectPreview;
pub use sessions::{
    MAX_SESSION_THUMBS, RoundMeta, SessionThumb, TrainingSessionRecord, capture_session_thumb,
    load_training_sessions,
};
pub use updates::{ReleaseInfo, StagedUpdate, UpdateCheck};

pub enum Request {
    Browse(Picker),
    ListFolders(bool),
    WriteCatalog(String, String),
    Relocate(Location, Location),
    DeleteProject(Location),
    WriteDisplay(String),
    WriteTools(String),
    WriteLayouts(String),
    WriteTablet(String),
    WriteActivity(String),
    SaveTrainingSession(TrainingSessionRecord, Vec<(usize, SessionThumb)>),
    DeleteTrainingSession(String),
    LoadTrainingSessionThumbs(Vec<String>),
    WriteKeys(String),
    WriteBrushes(String),
    PasteLayer,
    PasteReference,
    Rasterize(RasterJob),
    Fill(FillJob),
    Reference(PathBuf),
    Open(Location),
    Export {
        doc: Document,
        path: PathBuf,
        transparent: bool,
    },
    Save {
        location: Location,
        doc: Document,
        revision: u64,
        mode: SaveMode,
    },
    CheckUpdate {
        silent: bool,
    },
    DownloadUpdate(ReleaseInfo),
}

#[derive(Clone, Copy, Debug)]
pub enum SaveMode {
    Create,
    Replace,
}

#[derive(Debug)]
pub enum Reply {
    Picked(Purpose, Result<Option<PathBuf>, String>),
    Folders(io::Result<Vec<String>>),
    CatalogLoaded(io::Result<Catalog>),
    CatalogWritten(io::Result<()>),
    Relocated(Location, Location),
    DeletedProject(Location),
    DisplayLoaded(io::Result<String>),
    DisplayWritten(io::Result<()>),
    ToolsLoaded(io::Result<String>),
    ToolsWritten(io::Result<()>),
    EditorSettings(io::Result<String>),
    LayoutsLoaded(io::Result<String>),
    LayoutsWritten(io::Result<()>),
    TabletLoaded(String),
    TabletWritten(io::Result<()>),
    ActivityLoaded(io::Result<String>),
    ActivityWritten(io::Result<()>),
    TrainingSessionsLoaded(io::Result<Vec<TrainingSessionRecord>>),
    TrainingSessionThumbsLoaded(Vec<(String, Vec<(usize, SessionThumb)>)>),
    TrainingSessionSaved {
        id: String,
        result: io::Result<()>,
    },
    TrainingSessionDeleted {
        id: String,
        result: io::Result<()>,
    },
    BrushesLoaded(io::Result<String>),
    BrushesWritten(io::Result<()>),
    Pasted(Result<ImageData, String>),
    Rasterized(Result<BTreeMap<TileKey, Tile>, &'static str>),
    Filled(Result<FillResult, &'static str>),
    KeysLoaded(io::Result<String>),
    KeysWritten(io::Result<()>),
    Reference(Result<ImageData, String>),
    Opened(Document, Location, Option<ProjectPreview>),
    Saved(u64, Location, Option<ProjectPreview>),
    Exported,
    SlotOccupied,
    UpdateChecked {
        silent: bool,
        result: Result<UpdateCheck, String>,
    },
    UpdateDownloaded(Result<StagedUpdate, String>),
    Failed(String),
}

fn directory() -> io::Result<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .map(|p| p.join("InsomniaPainter"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No application data directory"))
}

fn store_text(file: &str, data: &str) -> io::Result<()> {
    replace(&directory()?.join(file), SaveMode::Replace, |writer| {
        writer.write_all(data.as_bytes())
    })
}

fn export_file(doc: &Document, path: &Path, transparent: bool) -> Reply {
    let Ok(format) = export::validate(path) else {
        return Reply::Failed("Choose an existing folder and a .png or .psd name".into());
    };
    if !path.parent().is_some_and(Path::is_dir) {
        return Reply::Failed("Choose an existing folder and a .png or .psd name".into());
    }
    let label = format.label();
    let result = replace(path, SaveMode::Create, |writer| match format {
        ExportFormat::Png => export::png(doc, transparent, writer),
        ExportFormat::Psd => export::psd(doc, transparent, writer),
    });
    match result {
        Ok(()) => Reply::Exported,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            Reply::Failed(format!("{label} exists. Choose a different name."))
        }
        Err(e) => Reply::Failed(format!("Could not export {label} • {e}")),
    }
}

impl Request {
    /// Read-only and snapshot jobs never race with preference or project writes,
    /// so the worker can execute them concurrently without stalling the queue.
    pub fn runs_concurrently(&self) -> bool {
        matches!(
            self,
            Self::Export { .. }
                | Self::Fill(_)
                | Self::Rasterize(_)
                | Self::PasteLayer
                | Self::PasteReference
                | Self::Reference(_)
                | Self::Browse(_)
                | Self::ListFolders(_)
                | Self::LoadTrainingSessionThumbs(_)
                | Self::CheckUpdate { .. }
                | Self::DownloadUpdate(_)
        )
    }

    pub fn run(self) -> Reply {
        self.execute()
            .unwrap_or_else(|e| Reply::Failed(e.to_string()))
    }

    fn execute(self) -> io::Result<Reply> {
        match self {
            Self::Browse(picker) => Ok(Reply::Picked(picker.purpose, picker.choose())),
            Self::ListFolders(private) => {
                Ok(Reply::Folders(location::folders(&directory()?, private)))
            }
            Self::DeleteProject(Location::Disk(_))
            | Self::Relocate(Location::Disk(_), _)
            | Self::Relocate(_, Location::Disk(_)) => {
                Ok(Reply::Failed("Manage PC files in your file manager".into()))
            }
            Self::WriteCatalog(text, sizes) => {
                Ok(Reply::CatalogWritten(Catalog::write(&text, &sizes)))
            }
            Self::DeleteProject(location) => {
                fs::remove_file(location.path(&directory()?))?;
                Ok(Reply::DeletedProject(location))
            }
            Self::Relocate(from, to) => match from.relocate(&to, &directory()?) {
                Ok(()) => Ok(Reply::Relocated(from, to)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    Ok(Reply::Failed("Name in use. Choose another name.".into()))
                }
                Err(e) => Err(e),
            },
            Self::WriteDisplay(text) => Ok(Reply::DisplayWritten(store_text("display.v1", &text))),
            Self::WriteTools(text) => Ok(Reply::ToolsWritten(store_text("tools.v1", &text))),
            Self::PasteLayer => Ok(Reply::Pasted(clipboard::read())),
            Self::PasteReference => Ok(Reply::Reference(clipboard::read())),
            Self::Rasterize(job) => Ok(Reply::Rasterized(job.run())),
            Self::Reference(path) => Ok(Reply::Reference(reference::load(path))),
            Self::Export {
                doc,
                path,
                transparent,
            } => Ok(export_file(&doc, &path, transparent)),
            Self::Fill(job) => Ok(Reply::Filled(job.run())),
            Self::WriteLayouts(text) => Ok(Reply::LayoutsWritten(store_text("layouts.v1", &text))),
            Self::WriteTablet(text) => Ok(Reply::TabletWritten(store_text("tablet.v1", &text))),
            Self::WriteActivity(text) => {
                Ok(Reply::ActivityWritten(store_text("activity.v1", &text)))
            }
            Self::SaveTrainingSession(record, thumbs) => {
                let id = record.id.clone();
                let result = sessions::save_training_session(&record, &thumbs);
                Ok(Reply::TrainingSessionSaved { id, result })
            }
            Self::DeleteTrainingSession(id) => {
                let result = sessions::delete_training_session(&id);
                Ok(Reply::TrainingSessionDeleted { id, result })
            }
            Self::LoadTrainingSessionThumbs(ids) => Ok(Reply::TrainingSessionThumbsLoaded(
                sessions::load_training_session_thumbs(&ids),
            )),
            Self::WriteBrushes(text) => Ok(Reply::BrushesWritten(store_text("brushes.v1", &text))),
            Self::WriteKeys(text) => Ok(Reply::KeysWritten(store_text("shortcuts.txt", &text))),
            Self::Open(location) => {
                let file = File::open(location.path(&directory()?))?;
                let doc = codec::decode(BufReader::new(file))?;
                let preview = ProjectPreview::capture(&doc, &location);
                Ok(Reply::Opened(doc, location, preview))
            }
            Self::Save {
                location,
                doc,
                revision,
                mode,
            } => {
                let path = location.path(&directory()?);
                if matches!(mode, SaveMode::Create) && path.try_exists()? {
                    if location == Location::Quick {
                        return Ok(Reply::SlotOccupied);
                    }
                    return Ok(Reply::Failed("Name in use. Choose another name.".into()));
                }
                replace(&path, mode, |writer| codec::encode(&doc, writer))?;
                let preview = ProjectPreview::capture(&doc, &location);
                Ok(Reply::Saved(revision, location, preview))
            }
            Self::CheckUpdate { silent } => Ok(Reply::UpdateChecked {
                silent,
                result: updates::check_latest(),
            }),
            Self::DownloadUpdate(release) => Ok(Reply::UpdateDownloaded(
                updates::download_and_verify(&release),
            )),
        }
    }
}

fn read_text(file: &str, limit: u64) -> io::Result<String> {
    let mut text = String::new();
    File::open(directory()?.join(file))?
        .take(limit + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(io::Error::other("Settings file too large"));
    }
    Ok(text)
}

pub fn load_display() -> io::Result<String> {
    read_text("display.v1", 256)
}

pub fn load_editor_settings() -> io::Result<String> {
    read_text("editor.txt", 4096)
}

pub fn load_layouts() -> io::Result<String> {
    read_text("layouts.v1", 4096)
}

pub fn load_tablet() -> io::Result<String> {
    read_text("tablet.v1", 65_536)
}

pub fn load_activity() -> io::Result<String> {
    read_text("activity.v1", 1_048_576)
}

pub fn load_brushes() -> io::Result<String> {
    read_text("brushes.v1", 65_536)
}

pub fn load_tools() -> io::Result<String> {
    // At most one short line per recipe, including the 256 personal slots.
    read_text("tools.v1", 65_536)
}

pub fn load_keys() -> io::Result<String> {
    read_text("shortcuts.txt", 65_536)
}

fn replace(
    path: &Path,
    mode: SaveMode,
    write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?
    }
    let temp = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let file = File::create_new(&temp)?;
    let result = (|| {
        let mut writer = BufWriter::new(file);
        write(&mut writer)?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        drop(writer);
        match mode {
            SaveMode::Replace => {
                // A Windows scanner can briefly hold either file after close.
                // Retry on the worker, keeping the original intact even on timeout.
                for delay in [8, 24, 64] {
                    match fs::rename(&temp, path) {
                        Err(e)
                            if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)) =>
                        {
                            thread::sleep(Duration::from_millis(delay))
                        }
                        result => return result,
                    }
                }
                fs::rename(&temp, path)
            }
            // Atomic create without overwriting an existing slot in a race.
            // Fall back on FAT32/exFAT/SMB volumes that do not support hard links.
            SaveMode::Create => match fs::hard_link(&temp, path) {
                Ok(()) => Ok(()),
                Err(e)
                    if e.kind() == io::ErrorKind::Unsupported
                        || (cfg!(windows) && matches!(e.raw_os_error(), Some(1 | 50))) =>
                {
                    if path.exists() {
                        Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            "Destination already exists",
                        ))
                    } else {
                        fs::rename(&temp, path)
                    }
                }
                Err(e) => Err(e),
            },
        }
    })();
    if result.is_err() || matches!(mode, SaveMode::Create) {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_picker_separates_library_roots() {
        let root = env::temp_dir().join(format!("insomnia-{}", Uuid::new_v4()));
        assert!(location::folders(&root, false).unwrap().is_empty());
        let public = root.join("projects");
        let private = root.join("private");
        let dirs = [
            public.join("folder_Ink"),
            public.join("unrelated"),
            private.join("folder_Study"),
        ];
        for dir in &dirs {
            fs::create_dir_all(dir).unwrap();
        }
        assert_eq!(location::folders(&root, false).unwrap(), ["Ink"]);
        assert_eq!(location::folders(&root, true).unwrap(), ["Study"]);
        for dir in dirs.into_iter().chain([public, private, root]) {
            fs::remove_dir(dir).unwrap();
        }
    }

    #[test]
    fn disk_project_round_trip_preserves_existing_file_on_collision() {
        let path = env::temp_dir().join(format!("insomnia-{}.insomnia", Uuid::new_v4()));
        let location = Location::Disk(path.clone());
        let save = |mode, title: &str| {
            Request::Save {
                doc: Document::new(title.into(), 32, 32).unwrap(),
                revision: 0,
                mode,
                location: location.clone(),
            }
            .run()
        };
        let read_title = || {
            let Reply::Opened(doc, _, _) = Request::Open(location.clone()).run() else {
                panic!("could not reopen temporary project");
            };
            doc.name
        };
        assert!(matches!(
            save(SaveMode::Create, "Original"),
            Reply::Saved(..)
        ));
        assert!(matches!(
            save(SaveMode::Create, "Collision"),
            Reply::Failed(_)
        ));
        assert_eq!(read_title(), "Original");
        assert!(matches!(
            save(SaveMode::Replace, "Updated"),
            Reply::Saved(..)
        ));
        assert_eq!(read_title(), "Updated");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn failed_write_preserves_existing_slot() {
        let path = env::temp_dir().join(format!("insomnia-{}", Uuid::new_v4()));
        replace(&path, SaveMode::Create, |out| out.write_all(b"previous")).unwrap();
        let failed = replace(&path, SaveMode::Replace, |out| {
            out.write_all(b"partial")?;
            Err(io::Error::other("test failure"))
        });
        assert!(failed.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"previous");
        replace(&path, SaveMode::Replace, |out| out.write_all(b"saved")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"saved");
        fs::remove_file(path).unwrap();
    }
}
