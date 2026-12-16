//! Starting other programs: the clip editor (H), "Open data folder" and the
//! links in About.
//!
//! The installed variant runs with UI access (PLAN.md §3 v0.6), and a program
//! it started itself would inherit it: that program could then type into
//! programs running as administrator. So with UI access, File Explorer starts
//! them (`explorer::shell_execute`), as it does from the Start menu, and they
//! run as any program does. Windows then gives us no handle to the editor's
//! process, so an edit is watched until the same clip is edited again or the
//! app exits (`edit.rs`). If File Explorer isn't running, nothing is started
//! and the caller shows the error.
//!
//! Without UI access, `ShellExecuteExW` starts them directly.
//!
//! Call these with the app state released: the shell may run a message loop.

use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

use crate::wide::to_wide;
use crate::{dlog, explorer, foreground};

/// Opens `file` (a program, folder, document or web link) with `params`.
pub fn open(file: &str, params: Option<&str>) -> Result<(), String> {
    if let Some(process) = start(file, params, false)? {
        unsafe {
            let _ = CloseHandle(process);
        }
    }
    Ok(())
}

/// Opens `file` in `editor` (a program name or path). Returns the editor's
/// process, if Windows started one we can watch.
pub fn open_with(editor: &str, file: &Path) -> Result<Option<HANDLE>, String> {
    start(editor, Some(&format!("\"{}\"", file.display())), true)
}

fn start(file: &str, params: Option<&str>, want_process: bool) -> Result<Option<HANDLE>, String> {
    if foreground::ui_access() {
        dlog!("starting a program through File Explorer, so it doesn't get UI access");
        return explorer::shell_execute(file, params.unwrap_or("")).map(|()| None);
    }
    let file_w = to_wide(file);
    let params_w = params.map(to_wide);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | if want_process { SEE_MASK_NOCLOSEPROCESS } else { Default::default() },
        lpVerb: w!("open"),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: params_w.as_ref().map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| e.message())?;
    Ok((want_process && !info.hProcess.is_invalid()).then_some(info.hProcess))
}
