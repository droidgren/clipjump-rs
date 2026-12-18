//! Windows' Open and Save As dialogs (`IFileOpenDialog`, `IFileSaveDialog`),
//! for the database backups (Maintenance in the tray menu). Through COM, so
//! no new DLL is imported.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FileOpenDialog, FileSaveDialog,
    IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::core::{Interface, PCWSTR, w};

use crate::wide::to_wide;
use crate::{dlog, strings};

/// The filters: database files first, then every file.
fn filters() -> [COMDLG_FILTERSPEC; 2] {
    [
        COMDLG_FILTERSPEC { pszName: w!("Clipjump Rust database (*.db)"), pszSpec: w!("*.db") },
        COMDLG_FILTERSPEC { pszName: w!("All files (*.*)"), pszSpec: w!("*.*") },
    ]
}

/// Asks where to save a backup, starting in `folder` with `name`. None if
/// cancelled. Replacing a file is asked about by the dialog.
pub fn save(owner: Option<HWND>, folder: Option<&Path>, name: &str) -> Option<PathBuf> {
    let r = unsafe {
        CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).and_then(|d| {
            let fd: IFileDialog = d.cast()?;
            prepare(&fd, folder, strings::BACKUP_TITLE, FOS_OVERWRITEPROMPT)?;
            let name = to_wide(name);
            fd.SetFileName(PCWSTR(name.as_ptr()))?;
            fd.SetDefaultExtension(w!("db"))?;
            d.Show(owner)?;
            path_of(&d.GetResult()?)
        })
    };
    finish(r)
}

/// Asks for a backup to restore, starting in `folder`. None if cancelled.
pub fn open(owner: Option<HWND>, folder: Option<&Path>) -> Option<PathBuf> {
    let r = unsafe {
        CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).and_then(|d| {
            let fd: IFileDialog = d.cast()?;
            prepare(&fd, folder, strings::RESTORE_TITLE, FOS_FILEMUSTEXIST)?;
            d.Show(owner)?;
            path_of(&d.GetResult()?)
        })
    };
    finish(r)
}

unsafe fn prepare(
    d: &IFileDialog,
    folder: Option<&Path>,
    title: &str,
    extra: windows::Win32::UI::Shell::FILEOPENDIALOGOPTIONS,
) -> windows::core::Result<()> {
    unsafe {
        d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | extra)?;
        d.SetFileTypes(&filters())?;
        let title = to_wide(title);
        d.SetTitle(PCWSTR(title.as_ptr()))?;
        if let Some(f) = folder {
            let f = to_wide(&f.to_string_lossy());
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(f.as_ptr()), None) {
                let _ = d.SetFolder(&item);
            }
        }
        Ok(())
    }
}

unsafe fn path_of(item: &IShellItem) -> windows::core::Result<PathBuf> {
    unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(PathBuf::from(s.map_err(|_| windows::core::Error::empty())?))
    }
}

/// Cancel (ERROR_CANCELLED) is None without a word; other errors are logged.
fn finish(r: windows::core::Result<PathBuf>) -> Option<PathBuf> {
    const CANCELLED: i32 = 0x800704C7_u32 as i32;
    r.inspect_err(|e| {
        if e.code().0 != CANCELLED {
            dlog!("file dialog: {e}");
        }
    })
    .ok()
}
