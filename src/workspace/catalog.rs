//! Home lists standard projects by path. No thumbnails or private filenames
//! are stored here. A missing index can be rebuilt from the project folders.
use std::{
    cmp::Reverse,
    collections::HashSet,
    fs,
    io::{self, ErrorKind},
    path::Path,
    time::SystemTime,
};

use super::{Location, read_text};

const INDEX: &str = "home.v1";
const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Default, Debug)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub last_folder: Option<(String, bool)>,
}

#[derive(Debug)]
pub struct Entry {
    pub location: Location,
    pub hidden: bool,
}

impl Catalog {
    pub fn load() -> io::Result<Self> {
        let text = match read_text(INDEX, MAX_BYTES) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        Self::scan(&super::directory()?, &text)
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
                catalog.entries.push(Entry { location, hidden });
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
            }));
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

    pub(super) fn write(text: &str) -> io::Result<()> {
        if text.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("Home index too large"));
        }
        super::store_text(INDEX, text)
    }

    pub fn visit(&mut self, location: &Location, previous: Option<&Location>) {
        if location.template() || matches!(location, Location::Disk(_)) {
            return;
        }
        if let Location::Named {
            folder, private, ..
        } = location
        {
            self.last_folder = Some((folder.clone(), *private));
        }
        if location.private() {
            return;
        }
        let mut hidden = false;
        self.entries.retain(|entry| {
            if entry.location.same_file(location)
                || previous.is_some_and(|p| entry.location.same_file(p))
            {
                hidden |= entry.hidden;
                return false;
            }
            true
        });
        self.entries.insert(
            0,
            Entry {
                location: location.clone(),
                hidden,
            },
        );
    }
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
