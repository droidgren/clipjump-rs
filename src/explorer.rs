//! File Explorer and the desktop (Action Mode C, X and F; PLAN.md §1.5):
//! the files selected and the folder open in the window in front, through
//! the shell's own window list (`IShellWindows`), as the original does with
//! `Shell.Application`.
//!
//! In Windows 11 one Explorer window can have tabs; each tab is in the list
//! under the same top-level window. The active tab is the first
//! `ShellTabWindowClass` child of the window.
//!
//! It also starts programs for the installed variant (`shell_execute`).
//!
//! COM runs on the UI thread, which is single-threaded (`CoInitializeEx` in
//! `app::run`). The calls go to Explorer's process, which answers quickly.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IDispatch, IServiceProvider};
use windows::Win32::System::Variant::{VARENUM, VARIANT, VT_I4};
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, IFolderView2, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellItem, IShellWindows,
    SID_STopLevelBrowser, SIGDN_FILESYSPATH, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GA_ROOT, GetAncestor, SW_SHOWNORMAL};
use windows::core::{BSTR, Interface, w};

use crate::foreground;

/// What kind of window `hwnd` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A File Explorer window.
    Folder,
    /// The desktop.
    Desktop,
}

/// Whether `hwnd` is File Explorer or the desktop.
pub fn kind(hwnd: HWND) -> Option<Kind> {
    match foreground::class_name(hwnd)?.as_str() {
        "CabinetWClass" | "ExploreWClass" => Some(Kind::Folder),
        "Progman" | "WorkerW" => Some(Kind::Desktop),
        _ => None,
    }
}

/// The paths of the items selected in `hwnd`, a File Explorer window or the
/// desktop. Items without a file system path (This PC, a phone) are left out.
pub fn selected_paths(hwnd: HWND) -> Result<Vec<String>, String> {
    let view = folder_view(hwnd)?;
    unsafe {
        // Fails when nothing is selected.
        let Ok(items) = view.GetSelection(false) else { return Ok(Vec::new()) };
        let n = items.GetCount().map_err(|e| e.message())?;
        let mut out = Vec::new();
        for i in 0..n {
            if let Ok(item) = items.GetItemAt(i)
                && let Some(p) = path_of(&item)
            {
                out.push(p);
            }
        }
        Ok(out)
    }
}

/// The path of the folder open in `hwnd`; None for a folder without one
/// (This PC, Recycle Bin).
pub fn folder_path(hwnd: HWND) -> Result<Option<String>, String> {
    let view = folder_view(hwnd)?;
    let folder: IShellItem = unsafe { view.GetFolder() }.map_err(|e| e.message())?;
    Ok(path_of(&folder))
}

fn path_of(item: &IShellItem) -> Option<String> {
    unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
    }
}

fn i4(v: i32) -> VARIANT {
    let mut var = VARIANT::default();
    unsafe {
        let inner = &mut *var.Anonymous.Anonymous;
        inner.vt = VARENUM(VT_I4.0);
        inner.Anonymous.lVal = v;
    }
    var
}

/// The desktop's browser, which Explorer's shell process runs.
fn desktop_browser(windows: &IShellWindows) -> windows::core::Result<IShellBrowser> {
    let mut h = 0;
    unsafe {
        let disp = windows.FindWindowSW(
            &i4(CSIDL_DESKTOP as i32),
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut h,
            SWFO_NEEDDISPATCH,
        )?;
        let sp: IServiceProvider = disp.cast()?;
        sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser)
    }
}

/// Opens `file` (a program, folder, document or link) with `params`, as if
/// started from the Start menu: File Explorer's shell process starts it, so
/// it runs as a program of its own, not as a child of ours. The installed
/// variant uses this (`launch.rs`), since its children would inherit its UI
/// access. Raymond Chen describes the way: the desktop's
/// `Shell.Application` (`IShellDispatch2::ShellExecute`).
pub fn shell_execute(file: &str, params: &str) -> Result<(), String> {
    let err = |e: windows::core::Error| format!("File Explorer could not start it: {}", e.message());
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).map_err(err)?;
        let browser = desktop_browser(&windows).map_err(err)?;
        let view = browser.QueryActiveShellView().map_err(err)?;
        let background: IDispatch = view.GetItemObject(SVGIO_BACKGROUND).map_err(err)?;
        let folder: IShellFolderViewDual = background.cast().map_err(err)?;
        let shell: IShellDispatch2 = folder.Application().map_err(err)?.cast().map_err(err)?;
        shell
            .ShellExecute(
                &BSTR::from(file),
                &VARIANT::from(params),
                &VARIANT::from(""),
                &VARIANT::from("open"),
                &VARIANT::from(SW_SHOWNORMAL.0),
            )
            .map_err(err)
    }
}

/// The view of the folder shown in `hwnd`.
fn folder_view(hwnd: HWND) -> Result<IFolderView2, String> {
    let k = kind(hwnd).ok_or("the window in front is not File Explorer or the desktop")?;
    let err = |e: windows::core::Error| format!("cannot ask File Explorer: {}", e.message());
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).map_err(err)?;
        let browser = match k {
            Kind::Desktop => desktop_browser(&windows).map_err(err)?,
            Kind::Folder => {
                let tab = FindWindowExW(Some(hwnd), None, w!("ShellTabWindowClass"), None).unwrap_or_default();
                let mut found: Option<IShellBrowser> = None;
                for i in 0..windows.Count().map_err(err)? {
                    let Ok(disp) = windows.Item(&i4(i)) else { continue };
                    let Ok(sp) = disp.cast::<IServiceProvider>() else { continue };
                    let Ok(b) = sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) else { continue };
                    let Ok(bw) = b.GetWindow() else { continue };
                    if GetAncestor(bw, GA_ROOT) != hwnd {
                        continue;
                    }
                    // The active tab, or the window itself before tabs.
                    if bw == tab || bw == hwnd {
                        found = Some(b);
                        break;
                    }
                    found.get_or_insert(b);
                }
                found.ok_or("File Explorer doesn't list this window")?
            }
        };
        let view = browser.QueryActiveShellView().map_err(err)?;
        view.cast::<IFolderView2>().map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    /// Explorer starts a program for us (the installed variant's way, see
    /// `launch.rs`). Needs File Explorer running; a console window may flash.
    /// Run with `cargo test -- --ignored shell_execute`.
    #[test]
    #[ignore]
    fn shell_execute_starts_a_program() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let out = std::env::temp_dir().join(format!("clipjump-rs-shell-execute-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&out);
        shell_execute("cmd.exe", &format!("/c echo ok> \"{}\"", out.display())).unwrap();
        let started = std::time::Instant::now();
        while !out.is_file() && started.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        let text = std::fs::read_to_string(&out).unwrap_or_default();
        let _ = std::fs::remove_file(&out);
        assert_eq!(text.trim(), "ok");
    }
}
