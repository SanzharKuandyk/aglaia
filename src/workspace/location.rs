use std::path::{Path, PathBuf};

/// Private locations are never listed on Home. This is display privacy only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Quick,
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

    pub fn private(&self) -> bool {
        matches!(self, Self::Named { private: true, .. })
    }

    pub fn template(&self) -> bool {
        matches!(self, Self::Named { template: true, .. })
    }

    pub(super) fn path(&self, dir: &Path) -> PathBuf {
        match self {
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
