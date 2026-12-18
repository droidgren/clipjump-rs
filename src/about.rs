//! The About box: a task dialog with the attribution and clickable links.
//! Its "Check for updates..." link asks the app window to check
//! (`app::WM_APP_COMMAND`), so the check runs as from the tray menu.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, S_OK, WPARAM};
use windows::Win32::UI::Controls::{
    TASKDIALOG_NOTIFICATIONS, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TDCBF_OK_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION,
    TDF_ENABLE_HYPERLINKS, TDF_USE_HICON_MAIN, TDN_HYPERLINK_CLICKED, TaskDialogIndirect,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, PostMessageW};
use windows::core::{HRESULT, PCWSTR};

use crate::app::WM_APP_COMMAND;
use crate::paths::{Install, Mode, Paths};
use crate::tray::Command;
use crate::wide::to_wide;
use crate::{dlog, foreground, launch, res, store, strings};

/// The href of About's "Check for updates..." link (`strings::ABOUT_CHECK_UPDATES`).
const UPDATE_LINK: &str = "clipjump-rs:check-updates";

/// Modal; returns when the dialog closes. `app` is the app window, which
/// gets the update link's command.
pub fn show(hinst: HINSTANCE, paths: &Paths, app: HWND) {
    let title = to_wide(strings::ABOUT_TITLE);
    let main = to_wide(&format!("{} {}", strings::APP_NAME, strings::VERSION));
    let content = to_wide(&format!(
        "{}\n\n{}\n\n{}\n{}",
        strings::ABOUT_TAGLINE,
        strings::ABOUT_ATTRIBUTION,
        strings::ABOUT_LICENSE,
        strings::ABOUT_CHECK_UPDATES
    ));
    let mode = match paths.mode {
        Mode::Portable => strings::MODE_PORTABLE,
        Mode::AppData => strings::MODE_APPDATA,
        Mode::Override => strings::MODE_OVERRIDE,
    };
    let install = match paths.install {
        Install::Portable => strings::INSTALL_PORTABLE,
        Install::ForYou => strings::INSTALL_FOR_YOU,
        Install::ForAllUsers => strings::INSTALL_FOR_ALL_USERS,
    };
    let admin = if foreground::ui_access() {
        strings::ADMIN_UI_ACCESS
    } else if foreground::we_are_elevated() {
        strings::ADMIN_ELEVATED
    } else {
        strings::ADMIN_PASSTHROUGH
    };
    let details = to_wide(&format!(
        "{}\n{install}\nMode: {mode}\nSettings: {}\nData: {}\n{}\n\n{admin}",
        strings::build_line(),
        paths.settings_file().display(),
        paths.data_dir().display(),
        strings::database_line(store::upkeep::size_on_disk(&paths.db_file()))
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
        lpCallbackData: app.0 as isize,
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

unsafe extern "system" fn callback(_hwnd: HWND, msg: u32, _w: WPARAM, l: LPARAM, app: isize) -> HRESULT {
    if TASKDIALOG_NOTIFICATIONS(msg as i32) == TDN_HYPERLINK_CLICKED {
        let url = unsafe { PCWSTR(l.0 as *const u16).to_string() }.unwrap_or_default();
        if url == UPDATE_LINK {
            let app = HWND(app as *mut core::ffi::c_void);
            let cmd = WPARAM(Command::CheckUpdates as usize);
            if let Err(e) = unsafe { PostMessageW(Some(app), WM_APP_COMMAND, cmd, LPARAM(0)) } {
                dlog!("cannot ask for an update check: {e}");
            }
            return S_OK;
        }
        // Only our own http(s) links are in the text, but check anyway.
        if (url.starts_with("https://") || url.starts_with("http://"))
            && let Err(e) = launch::open(&url, None)
        {
            dlog!("cannot open a link from About: {e}");
        }
    }
    S_OK
}
