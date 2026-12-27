//! Home lists standard projects by path. Thumbnails are session-only and
//! private projects never enter this index.
use std::{
    cmp::Reverse,
    collections::HashSet,
    fs,
    io::{self, ErrorKind},
    path::Path,
    time::SystemTime,
};

use super::preview::ProjectPreview;
use super::{Location, codec, read_text};
use crate::document::MAX_SIDE;

const INDEX: &str = "home.v1";
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const SIZES_INDEX: &str = "canvas-sizes.v1";
pub const RECENT_SIZE_LIMIT: usize = 6;

#[derive(Default, Debug)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub last_folder: Option<(String, bool)>,
    pub recent_sizes: Vec<(u32, u32)>,
}

#[derive(Debug)]
pub struct Entry {
    pub location: Location,
    pub hidden: bool,
    pub preview: Option<ProjectPreview>,
}

impl Catalog {
    pub fn load() -> io::Result<Self> {
        let text = match read_text(INDEX, MAX_BYTES) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let mut catalog = Self::scan(&super::directory()?, &text)?;
        if let Ok(sizes) = read_text(SIZES_INDEX, 1024) {
            for line in sizes.lines().rev() {
                if let Some((width, height)) = line.split_once('\t')
                    && let (Ok(width), Ok(height)) = (width.parse(), height.parse())
                {
                    catalog.record_size((width, height));
                }
            }
        }
        Ok(catalog)
    }

    fn scan(root: &Path, text: &str) -> io::Result<Self> {
        let mut catalog = Self::default();
        let invalid = || io::Error::new(ErrorKind::InvalidData, "Invalid Home index");
        for line in text.lines() {
            let (kind, path) = line.split_once('\t').ok_or_else(invalid)?;
            if matches!(kind, "folder" | "private") {
                Location::named(path, "x", false, false).map_err(|_| invalid())?;
                catalog.last_folder = Some((path.into(), kind == "private"));
                continue;
            }
            let hidden = match kind {
                "hide" => true,
                "show" => false,
                _ => return Err(invalid()),
            };
            let location = if path == "quick" {
                Location::Quick
            } else {
                let (folder, name) = path.split_once('\t').ok_or_else(invalid)?;
                Location::named(folder, name, false, false).map_err(|_| invalid())?
            };
            if location.path(root).try_exists()? {
                catalog.entries.push(Entry {
                    location,
                    hidden,
                    preview: None,
                });
            }
        }

        // Older versions had no index. Import their files by modification time
        // behind the explicit open order. Never walk the private tree.
        let indexed: HashSet<_> = catalog
            .entries
            .iter()
            .map(|entry| entry.location.key())
            .collect();
        let mut discovered = Vec::new();
        let mut discover = |location: Location| {
            let path = location.path(root);
            if !indexed.contains(&location.key())
                && let Ok(meta) = path.symlink_metadata()
                && meta.is_file()
            {
                discovered.push((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), location));
            }
        };
        discover(Location::Quick);
        let projects = root.join("projects");
        if projects.try_exists()? {
            for folder in fs::read_dir(projects)? {
                let folder = folder?;
                if !folder.file_type()?.is_dir() {
                    continue;
                }
                let dir = folder.file_name();
                let Some(group) = dir.to_str().and_then(|s| s.strip_prefix("folder_")) else {
                    continue;
                };
                for item in fs::read_dir(folder.path())? {
                    let file = item?.file_name();
                    if let Some(name) = file
                        .to_str()
                        .and_then(|s| s.strip_prefix("project_")?.strip_suffix(".insomnia"))
                        && let Ok(location) = Location::named(group, name, false, false)
                    {
                        discover(location);
                    }
                }
            }
        }
        discovered.sort_by_key(|entry| Reverse(entry.0));
        catalog
            .entries
            .extend(discovered.into_iter().map(|(_, location)| Entry {
                location,
                hidden: false,
                preview: None,
            }));
        // Read only the small headers of visible standard projects, never
        // decode artwork just to suggest dimensions on startup.
        let sizes: Vec<_> = catalog
            .entries
            .iter()
            .filter(|entry| !entry.hidden)
            .take(RECENT_SIZE_LIMIT * 2)
            .filter_map(|entry| project_size(root, &entry.location))
            .collect();
        for size in sizes.into_iter().rev() {
            catalog.record_size(size);
        }
        Ok(catalog)
    }

    pub fn encode(&self) -> String {
        // Validated folder and project names cannot contain tabs or newlines.
        let mut text = String::new();
        if let Some((folder, private)) = &self.last_folder {
            text.push_str(if *private { "private\t" } else { "folder\t" });
            text.push_str(folder);
            text.push('\n');
        }
        for entry in &self.entries {
            if matches!(entry.location, Location::Disk(_)) {
                continue;
            }
            text.push_str(if entry.hidden { "hide\t" } else { "show\t" });
            match &entry.location {
                Location::Disk(_) => unreachable!("PC files have no library entry"),
                Location::Quick => text.push_str("quick"),
                Location::Named { folder, name, .. } => {
                    text.push_str(folder);
                    text.push('\t');
                    text.push_str(name);
                }
            }
            text.push('\n');
        }
        text
    }

    pub fn record_size(&mut self, size: (u32, u32)) {
        if !(1..=MAX_SIDE).contains(&size.0) || !(1..=MAX_SIDE).contains(&size.1) {
            return;
        }
        self.recent_sizes.retain(|previous| *previous != size);
        self.recent_sizes.insert(0, size);
        self.recent_sizes.truncate(RECENT_SIZE_LIMIT);
    }

    pub fn encode_sizes(&self) -> String {
        self.recent_sizes
            .iter()
            .map(|(w, h)| format!("{w}\t{h}\n"))
            .collect()
    }

    pub(super) fn write(text: &str, sizes: &str) -> io::Result<()> {
        if text.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("Home index too large"));
        }
        super::store_text(INDEX, text)?;
        super::store_text(SIZES_INDEX, sizes)
    }

    pub fn visit(&mut self, location: &Location, previous: Option<&Location>) {
        if location.template() {
            if let Some(previous) = previous {
                self.entries
                    .retain(|entry| !entry.location.same_file(previous));
            }
            return;
        }
        if matches!(location, Location::Disk(_)) {
            return;
        }
        if let Location::Named {
            folder, private, ..
        } = location
        {
            self.last_folder = Some((folder.clone(), *private));
        }
        if location.private() {
            // Moving a standard project to Private removes public index metadata.
            if let Some(previous) = previous {
                self.entries
                    .retain(|entry| !entry.location.same_file(previous));
            }
            return;
        }
        let mut hidden = false;
        let mut preview = None;
        self.entries.retain_mut(|entry| {
            if entry.location.same_file(location)
                || previous.is_some_and(|p| entry.location.same_file(p))
            {
                hidden |= entry.hidden;
                if preview.is_none() {
                    preview = entry.preview.take();
                }
                return false;
            }
            true
        });
        self.entries.insert(
            0,
            Entry {
                location: location.clone(),
                hidden,
                preview,
            },
        );
    }
}

fn project_size(root: &Path, location: &Location) -> Option<(u32, u32)> {
    if location.private() || location.template() || matches!(location, Location::Disk(_)) {
        return None;
    }
    let path = location.path(root);
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    codec::dimensions(fs::File::open(path).ok()?).ok()
}

impl Location {
    fn key(&self) -> String {
        let path = self.path(Path::new("")).to_string_lossy().into_owned();
        if cfg!(windows) {
            path.to_lowercase()
        } else {
            path
        }
    }

    pub fn same_file(&self, other: &Self) -> bool {
        self == other || (cfg!(windows) && self.key() == other.key())
    }

    // Linking first makes a collision harmless, even if another instance
    // creates the destination during this operation. Keep the original on failure.
    pub(super) fn relocate(&self, to: &Self, root: &Path) -> io::Result<()> {
        let from = self.path(root);
        let dest = to.path(root);
        fs::create_dir_all(dest.parent().expect("project folder"))?;
        fs::hard_link(&from, &dest)?;
        fs::remove_file(from)
    }
}

#[cfg(test)]
mod tests {
    use std::env::temp_dir;
    use uuid::Uuid;

    #[test]
    fn recent_sizes_are_bounded_deduplicated_and_ordered() {
        let mut catalog = Catalog::default();
        for side in 1..=10 {
            catalog.record_size((side, 100));
        }
        catalog.record_size((8, 100));
        catalog.record_size((0, 100));
        assert_eq!(
            catalog.recent_sizes,
            vec![(8, 100), (10, 100), (9, 100), (7, 100), (6, 100), (5, 100)]
        );
        assert_eq!(catalog.encode_sizes().lines().count(), RECENT_SIZE_LIMIT);
    }

    use super::*;

    #[test]
    fn import_move_and_restore_preserve_privacy_and_content() {
        let root = temp_dir().join(Uuid::new_v4().to_string());
        let old = Location::named("Studies", "Bird", false, false).unwrap();
        let new = Location::named("Art", "Feathers", false, false).unwrap();
        let private = Location::named("Studies", "Secret", true, false).unwrap();
        let template = Location::named("Art", "Template", false, true).unwrap();
        for loc in [&old, &private, &template] {
            let path = loc.path(&root);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"not decoded").unwrap();
        }
        let mut catalog = Catalog::scan(&root, "").unwrap();
        assert_eq!(catalog.entries.len(), 1);
        catalog.entries[0].hidden = true;
        old.relocate(&new, &root).unwrap();
        catalog.visit(&new, Some(&old));
        catalog.visit(&private, None);
        let text = catalog.encode();
        assert!(!text.contains("Secret"));
        let restored = Catalog::scan(&root, &text).unwrap();
        assert_eq!(restored.entries.len(), 1);
        assert!(restored.entries[0].hidden);
        assert_eq!(restored.entries[0].location, new);
        assert_eq!(restored.last_folder, Some(("Studies".into(), true)));
        assert!(!old.path(&root).exists());
        fs::write(old.path(&root), b"original").unwrap();
        assert!(new.relocate(&old, &root).is_err());
        assert_eq!(fs::read(old.path(&root)).unwrap(), b"original");
        assert_eq!(fs::read(new.path(&root)).unwrap(), b"not decoded");
        fs::remove_dir_all(root).unwrap();
    }
}
