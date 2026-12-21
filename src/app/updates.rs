//! Application state machine for GitHub Releases update checks, verified
//! staging downloads, and dirty-draft-safe installer handoff.

use crate::workspace::updates::{self, ReleaseInfo, StagedUpdate, UpdateCheck};

use super::{App, Intent, Request};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum UpdateState {
    #[default]
    Idle,
    Checking {
        silent: bool,
    },
    UpToDate,
    Available(ReleaseInfo),
    Downloading(ReleaseInfo),
    Ready(StagedUpdate),
    Failed(String),
}

impl UpdateState {
    pub(super) fn header_badge(&self) -> Option<(String, bool)> {
        match self {
            Self::Available(info) => Some((format!("Update v{}", info.version), false)),
            Self::Ready(staged) => Some((format!("Install v{}", staged.version), true)),
            _ => None,
        }
    }
}

impl App {
    pub(super) fn check_updates(&mut self, silent: bool) {
        if matches!(
            self.updates,
            UpdateState::Checking { .. } | UpdateState::Downloading(_)
        ) {
            return;
        }
        let Some(jobs) = &self.io.jobs else {
            if !silent {
                self.updates = UpdateState::Failed("Background worker unavailable".into());
            }
            return;
        };
        if jobs.send(Request::CheckUpdate { silent }).is_ok() {
            self.updates = UpdateState::Checking { silent };
        } else if !silent {
            self.updates = UpdateState::Failed("Could not start update check".into());
        }
    }

    pub(super) fn download_update(&mut self) {
        let UpdateState::Available(release) = self.updates.clone() else {
            return;
        };
        let Some(jobs) = &self.io.jobs else {
            self.updates = UpdateState::Failed("Background worker unavailable".into());
            return;
        };
        if jobs.send(Request::DownloadUpdate(release.clone())).is_ok() {
            self.updates = UpdateState::Downloading(release);
        } else {
            self.updates = UpdateState::Failed("Could not start update download".into());
        }
    }

    pub(super) fn request_install_update(&mut self) {
        if matches!(self.updates, UpdateState::Ready(_)) {
            self.request(Intent::InstallUpdate);
        }
    }

    pub(super) fn update_checked(&mut self, silent: bool, result: Result<UpdateCheck, String>) {
        // Keep an already-downloaded verified installer ready if a silent check raced it.
        if matches!(
            self.updates,
            UpdateState::Downloading(_) | UpdateState::Ready(_)
        ) {
            return;
        }
        match result {
            Ok(UpdateCheck::Available(info)) => {
                self.updates = UpdateState::Available(info);
            }
            Ok(UpdateCheck::UpToDate { .. }) => {
                self.updates = if silent {
                    UpdateState::Idle
                } else {
                    UpdateState::UpToDate
                };
            }
            Err(error) => {
                self.updates = if silent {
                    UpdateState::Idle
                } else {
                    UpdateState::Failed(error)
                };
            }
        }
    }

    pub(super) fn update_downloaded(&mut self, result: Result<StagedUpdate, String>) {
        match result {
            Ok(staged) => {
                self.updates = UpdateState::Ready(staged);
            }
            Err(error) => {
                self.updates = UpdateState::Failed(error);
            }
        }
    }

    pub(super) fn launch_staged_update(&mut self) {
        let UpdateState::Ready(staged) = self.updates.clone() else {
            return;
        };
        match updates::launch_installer(&staged) {
            Ok(()) => self.close_with_tools(),
            Err(error) => {
                self.updates = UpdateState::Failed(error.clone());
                self.notice = error;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::{
        app::{App, Intent, Overlay, updates::UpdateState},
        workspace::updates::{ReleaseInfo, StagedUpdate, UpdateCheck, Version},
    };

    #[test]
    fn silent_check_failures_stay_quiet_while_manual_checks_report_errors() {
        let mut app = App::new();
        app.update_checked(true, Err("offline".into()));
        assert_eq!(app.updates, UpdateState::Idle);

        app.update_checked(false, Err("offline".into()));
        assert_eq!(app.updates, UpdateState::Failed("offline".into()));

        let info = ReleaseInfo {
            version: Version::parse("0.3.0").unwrap(),
            tag: "v0.3.0".into(),
            asset_name: "Insomnia-0.3.0-windows-x64-setup.exe".into(),
            asset_url: "https://github.com/SanzharKuandyk/insomnia/releases/download/v0.3.0/Insomnia-0.3.0-windows-x64-setup.exe".into(),
            asset_size: 1024,
            checksums_url: "https://github.com/SanzharKuandyk/insomnia/releases/download/v0.3.0/SHA256SUMS.txt".into(),
            release_url: "https://github.com/SanzharKuandyk/insomnia/releases/tag/v0.3.0".into(),
        };
        app.update_checked(true, Ok(UpdateCheck::Available(info.clone())));
        assert_eq!(app.updates, UpdateState::Available(info));
        assert_eq!(
            app.updates.header_badge(),
            Some(("Update v0.3.0".into(), false))
        );
    }

    #[test]
    fn installing_update_with_unsaved_canvas_prompts_before_exit() {
        let mut app = App::new();
        app.editor.session.begin((64., 64.).into()).unwrap();
        app.editor.session.finish();
        assert!(app.dirty());

        app.updates = UpdateState::Ready(StagedUpdate {
            version: "0.3.0".into(),
            installer: PathBuf::from("Insomnia-0.3.0-windows-x64-setup.exe"),
            sha256: "a".repeat(64),
        });
        app.request_install_update();
        assert!(matches!(
            app.overlay,
            Overlay::Confirm(Intent::InstallUpdate)
        ));
        assert!(app.running);
    }
}
