//! File Explorer and the desktop (Action Mode C, X and F; PLAN.md §1.5):
//! the files selected and the folder open in the window in front, through
//! the shell's own window list (`IShellWindows`), as the original does with
//! `Shell.Application`.
//!
//! In Windows 11 one Explorer window can have tabs; each tab is in the list
//! under the same top-level window. The active tab is the first
//! `ShellTabWindowClass` child of the window.
//!
//! COM runs on the UI thread, which is single-threaded (`CoInitializeEx` in
//! `app::run`). The calls go to Explorer's process, which answers quickly.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IServiceProvider};
use windows::Win32::System::Variant::{VARENUM, VARIANT, VT_I4};
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, IFolderView2, IShellBrowser, IShellItem, IShellWindows, SID_STopLevelBrowser, SIGDN_FILESYSPATH,
    SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GA_ROOT, GetAncestor};
use windows::core::{Interface, w};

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

/// The view of the folder shown in `hwnd`.
fn folder_view(hwnd: HWND) -> Result<IFolderView2, String> {
    let k = kind(hwnd).ok_or("the window in front is not File Explorer or the desktop")?;
    let err = |e: windows::core::Error| format!("cannot ask File Explorer: {}", e.message());
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).map_err(err)?;
        let browser = match k {
            Kind::Desktop => {
                let mut h = 0;
                let disp = windows
                    .FindWindowSW(
                        &i4(CSIDL_DESKTOP as i32),
                        &VARIANT::default(),
                        SWC_DESKTOP,
                        &mut h,
                        SWFO_NEEDDISPATCH,
                    )
                    .map_err(err)?;
                let sp: IServiceProvider = disp.cast().map_err(err)?;
                sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser).map_err(err)?
            }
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
