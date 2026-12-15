//! The system picker chooses a destination. Actual reads, writes and collision
//! checks still go through the workspace worker and the normal draft codec.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    OpenProject,
    SaveProject,
    ExportPng,
    ExportPsd,
    ReferencePng,
}

impl Purpose {
    pub fn extension(self) -> &'static str {
        match self {
            Self::OpenProject | Self::SaveProject => "insomnia",
            Self::ExportPng | Self::ReferencePng => "png",
            Self::ExportPsd => "psd",
        }
    }

    pub fn accepts(self, path: &Path) -> bool {
        path.is_absolute()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(self.extension()))
    }
}

pub struct Picker {
    pub purpose: Purpose,
    initial: PathBuf,
    #[cfg(windows)]
    owner: isize,
}

impl Picker {
    pub fn new(purpose: Purpose, initial: PathBuf) -> Self {
        #[cfg(windows)]
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
        Self {
            purpose,
            initial,
            #[cfg(windows)]
            // SAFETY: Query our own UI thread before handing work to the worker.
            // The close handler keeps the owner alive while a request is pending.
            owner: unsafe { GetActiveWindow() },
        }
    }

    #[cfg(not(windows))]
    pub fn choose(self) -> Result<Option<PathBuf>, String> {
        let _ = self.initial;
        Err("System file dialogs require Windows".into())
    }

    #[cfg(windows)]
    pub fn choose(self) -> Result<Option<PathBuf>, String> {
        use std::{
            ffi::OsString,
            mem::{size_of, zeroed},
            os::windows::ffi::{OsStrExt, OsStringExt},
        };

        use windows_sys::Win32::UI::Controls::Dialogs::{
            CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_DONTADDTORECENT,
            OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
            OFN_NOTESTFILECREATE, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };

        const PATH_CAPACITY: usize = 32768;
        let open = matches!(self.purpose, Purpose::OpenProject | Purpose::ReferencePng);
        let extension = self.purpose.extension();
        let filter = format!("{extension} files (*.{extension})\0*.{extension}\0\0")
            .encode_utf16()
            .collect::<Vec<_>>();
        let default_ext = format!("{extension}\0").encode_utf16().collect::<Vec<_>>();
        let (directory, filename) = if open {
            (self.initial.as_path(), None)
        } else {
            (
                self.initial.parent().unwrap_or(Path::new("")),
                self.initial.file_name(),
            )
        };
        let mut folder = directory.as_os_str().encode_wide().collect::<Vec<_>>();
        if folder.contains(&0) {
            return Err("Invalid folder".into());
        }
        folder.push(0);
        let mut path = filename
            .unwrap_or_default()
            .encode_wide()
            .collect::<Vec<_>>();
        if path.len() >= PATH_CAPACITY || path.contains(&0) {
            return Err("Invalid path".into());
        }
        path.resize(PATH_CAPACITY, 0);

        // SAFETY: OPENFILENAMEW is a C structure with nullable pointer and
        // callback fields. The UTF-16 buffers outlive this synchronous
        // call. nMaxFile is measured in writable UTF-16 code units.
        let mut dialog: OPENFILENAMEW = unsafe { zeroed() };
        dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = self.owner;
        dialog.lpstrFilter = filter.as_ptr();
        dialog.nFilterIndex = 1;
        dialog.lpstrDefExt = default_ext.as_ptr();
        if folder.len() > 1 {
            dialog.lpstrInitialDir = folder.as_ptr();
        }
        dialog.lpstrFile = path.as_mut_ptr();
        dialog.nMaxFile = path.len() as u32;
        dialog.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_HIDEREADONLY
            | OFN_PATHMUSTEXIST
            | if open {
                OFN_FILEMUSTEXIST
            } else {
                OFN_NOTESTFILECREATE
            };
        // SAFETY: The structure and buffers above remain live on this thread.
        let ok = unsafe {
            if open {
                GetOpenFileNameW(&mut dialog)
            } else {
                GetSaveFileNameW(&mut dialog)
            }
        };
        if ok == 0 {
            // SAFETY: This reads the calling thread's last common dialog error.
            return if unsafe { CommDlgExtendedError() } == 0 {
                Ok(None)
            } else {
                Err("Could not open the Windows file dialog".into())
            };
        }
        let len = path.iter().position(|&c| c == 0).ok_or("Path too long")?;
        let chosen = PathBuf::from(OsString::from_wide(&path[..len]));
        if !self.purpose.accepts(&chosen) {
            return Err(format!("Choose a .{extension} file"));
        }
        Ok(Some(chosen))
    }
}
