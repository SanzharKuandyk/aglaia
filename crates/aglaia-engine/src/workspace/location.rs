use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::document::MAX_NAME;

/// Private locations are never listed on Home. This is display privacy only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Quick,
    /// Explicitly chosen local file. Never indexed or deleted by Home.
    Disk(PathBuf),
    Named {
        folder: String,
        name: String,
        private: bool,
        template: bool,
    },
}

impl Location {
    pub fn named(
        folder: &str,
        name: &str,
        private: bool,
        template: bool,
    ) -> Result<Self, &'static str> {
        fn valid(s: &str) -> bool {
            !s.is_empty()
                && s.len() <= 48
                && s.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        }
        let (folder, name) = (folder.trim(), name.trim());
        if !valid(folder) || !valid(name) {
            return Err("Use letters, numbers, spaces, - or _ (1–48 bytes).");
        }
        Ok(Self::Named {
            folder: folder.into(),
            name: name.into(),
            private,
            template,
        })
    }

    pub fn title(&self) -> Option<&str> {
        match self {
            Self::Quick => None,
            Self::Named { name, .. } => Some(name),
            Self::Disk(path) => path.file_stem()?.to_str().filter(|s| {
                !s.trim().is_empty() && s.len() <= MAX_NAME && !s.chars().any(char::is_control)
            }),
        }
    }

    pub fn private(&self) -> bool {
        matches!(self, Self::Named { private: true, .. })
    }

    pub fn template(&self) -> bool {
        matches!(self, Self::Named { template: true, .. })
    }

    pub(super) fn path(&self, dir: &Path) -> PathBuf {
        match self {
            Self::Disk(path) => path.clone(),
            Self::Quick => dir.join("quick.insomnia"),
            Self::Named { folder, name, .. } => dir
                .join(if self.private() {
                    "private"
                } else {
                    "projects"
                })
                .join(format!("folder_{folder}"))
                .join(format!(
                    "{}_{name}.insomnia",
                    if self.template() {
                        "template"
                    } else {
                        "project"
                    }
                )),
        }
    }
}

/// Enumerate only the requested library, including template-only folders.
/// The private tree is read only when the user explicitly requests it.
pub(super) fn folders(root: &Path, private: bool) -> io::Result<Vec<String>> {
    let dir = root.join(if private { "private" } else { "projects" });
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        if entry.file_type()?.is_dir()
            && let Some(folder) = name.to_str().and_then(|name| name.strip_prefix("folder_"))
            && Location::named(folder, "x", private, false).is_ok()
        {
            names.push(folder.to_owned());
        }
    }
    names.sort_by_cached_key(|s| s.to_lowercase());
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_are_distinct_and_reject_traversal() {
        for bad in ["..", "C:", "/", "a\\b", "a.b", ""] {
            assert!(Location::named(bad, "x", true, false).is_err());
            assert!(Location::named("x", bad, false, false).is_err());
        }
        let path = |p, t| {
            Location::named("studies", "顔", p, t)
                .unwrap()
                .path(Path::new("data"))
        };
        assert_ne!(path(true, false), path(false, false));
        assert_ne!(path(true, true), path(true, false));
    }
}
