//! The About box: a task dialog with the attribution and clickable links.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, S_OK, WPARAM};
use windows::Win32::UI::Controls::{
    TASKDIALOG_NOTIFICATIONS, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TDCBF_OK_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION,
    TDF_ENABLE_HYPERLINKS, TDF_USE_HICON_MAIN, TDN_HYPERLINK_CLICKED, TaskDialogIndirect,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, SW_SHOWNORMAL};
use windows::core::{HRESULT, PCWSTR, w};

use crate::paths::{Mode, Paths};
use crate::wide::to_wide;
use crate::{dlog, res, strings};

/// Modal; returns when the dialog closes.
pub fn show(hinst: HINSTANCE, paths: &Paths) {
    let title = to_wide(strings::ABOUT_TITLE);
    let main = to_wide(&format!("{} {}", strings::APP_NAME, strings::VERSION));
    let content =
        to_wide(&format!("{}\n\n{}\n\n{}", strings::ABOUT_TAGLINE, strings::ABOUT_ATTRIBUTION, strings::ABOUT_LICENSE));
    let mode = match paths.mode {
        Mode::Portable => strings::MODE_PORTABLE,
        Mode::AppData => strings::MODE_APPDATA,
        Mode::Override => strings::MODE_OVERRIDE,
    };
    let details = to_wide(&format!(
        "Mode: {mode}\nSettings: {}\nData: {}",
        paths.settings_file().display(),
        paths.data_dir().display()
    ));
    let show_details = to_wide(strings::ABOUT_DETAILS_SHOW);
    let hide_details = to_wide(strings::ABOUT_DETAILS_HIDE);

    let icon = res::load_app_icon(hinst, true).ok();

    let mut flags = TDF_ENABLE_HYPERLINKS | TDF_ALLOW_DIALOG_CANCELLATION;
    let mut main_icon = TASKDIALOGCONFIG_0::default();
    if let Some(i) = icon {
        flags |= TDF_USE_HICON_MAIN;
        main_icon.hMainIcon = i;
    }

    // TASKDIALOGCONFIG is packed(1): set every field here, never through a reference.
    let cfg = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        // No owner: the dialog gets its own taskbar button and can't hide
        // behind other windows with our invisible window as its parent.
        hwndParent: HWND::default(),
        hInstance: hinst,
        dwFlags: flags,
        dwCommonButtons: TDCBF_OK_BUTTON,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        Anonymous1: main_icon,
        pszMainInstruction: PCWSTR(main.as_ptr()),
        pszContent: PCWSTR(content.as_ptr()),
        pszExpandedInformation: PCWSTR(details.as_ptr()),
        pszExpandedControlText: PCWSTR(hide_details.as_ptr()),
        pszCollapsedControlText: PCWSTR(show_details.as_ptr()),
        pfCallback: Some(callback),
        ..Default::default()
    };

    if let Err(e) = unsafe { TaskDialogIndirect(&cfg, None, None, None) } {
        dlog!("TaskDialogIndirect failed: {e}");
    }
    if let Some(i) = icon {
        unsafe {
            let _ = DestroyIcon(i);
        }
    }
}

unsafe extern "system" fn callback(hwnd: HWND, msg: u32, _w: WPARAM, l: LPARAM, _ref: isize) -> HRESULT {
    if TASKDIALOG_NOTIFICATIONS(msg as i32) == TDN_HYPERLINK_CLICKED {
        let href = PCWSTR(l.0 as *const u16);
        // Only our own http(s) links are in the text, but check anyway.
        let ok =
            unsafe { href.to_string() }.map(|s| s.starts_with("https://") || s.starts_with("http://")).unwrap_or(false);
        if ok {
            unsafe { ShellExecuteW(Some(hwnd), w!("open"), href, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        }
    }
    S_OK
}
