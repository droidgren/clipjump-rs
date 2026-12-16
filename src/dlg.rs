//! Helpers for the dialogs made from templates in the `.rc` file (Settings,
//! Tags, Common Formats).

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED, CheckDlgButton, IsDlgButtonChecked};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CB_ADDSTRING, CB_GETCURSEL, CB_GETITEMDATA, CB_SETCURSEL, CB_SETITEMDATA, DestroyIcon, GetDlgItem,
    GetWindowTextLengthW, GetWindowTextW, HICON, ICON_BIG, ICON_SMALL, MESSAGEBOX_STYLE, MessageBoxW,
    SendDlgItemMessageW, SendMessageW, SetDlgItemTextW, WM_SETICON,
};
use windows::core::PCWSTR;

use crate::res;
use crate::wide::to_wide;

/// Posted by a dialog opened from paste mode to itself in `WM_INITDIALOG`:
/// once it is visible, it asks again to come to the front
/// (`foreground::bring_to_front`), in case the first try was too early.
pub const WM_DLG_FRONT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;

/// Brings the dialog to the front now and once more after it is shown.
pub fn to_front(hwnd: HWND) {
    crate::foreground::bring_to_front(hwnd);
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(hwnd), WM_DLG_FRONT, WPARAM(0), LPARAM(0));
    }
}

pub fn item(hwnd: HWND, id: i32) -> Option<HWND> {
    unsafe { GetDlgItem(Some(hwnd), id) }.ok()
}

pub fn set_text(hwnd: HWND, id: i32, s: &str) {
    let w = to_wide(s);
    unsafe {
        let _ = SetDlgItemTextW(hwnd, id, PCWSTR(w.as_ptr()));
    }
}

/// A control's whole text, untrimmed.
pub fn raw_text(hwnd: HWND, id: i32) -> String {
    let Some(h) = item(hwnd, id) else { return String::new() };
    unsafe {
        let len = GetWindowTextLengthW(h).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(h, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..n.min(len)])
    }
}

/// A control's text without spaces at either end.
pub fn text(hwnd: HWND, id: i32) -> String {
    raw_text(hwnd, id).trim().to_string()
}

pub fn set_check(hwnd: HWND, id: i32, on: bool) {
    unsafe {
        let _ = CheckDlgButton(hwnd, id, if on { BST_CHECKED } else { BST_UNCHECKED });
    }
}

pub fn checked(hwnd: HWND, id: i32) -> bool {
    unsafe { IsDlgButtonChecked(hwnd, id) == BST_CHECKED.0 }
}

pub fn enable(hwnd: HWND, id: i32, on: bool) {
    if let Some(h) = item(hwnd, id) {
        unsafe {
            let _ = EnableWindow(h, on);
        }
    }
}

pub fn combo_add(hwnd: HWND, id: i32, label: &str, data: usize) -> usize {
    let w = to_wide(label);
    unsafe {
        let i = SendDlgItemMessageW(hwnd, id, CB_ADDSTRING, WPARAM(0), LPARAM(w.as_ptr() as isize)).0 as usize;
        SendDlgItemMessageW(hwnd, id, CB_SETITEMDATA, WPARAM(i), LPARAM(data as isize));
        i
    }
}

pub fn combo_select(hwnd: HWND, id: i32, index: usize) {
    unsafe {
        SendDlgItemMessageW(hwnd, id, CB_SETCURSEL, WPARAM(index), LPARAM(0));
    }
}

/// The item data of the selected entry.
pub fn combo_value(hwnd: HWND, id: i32) -> Option<usize> {
    unsafe {
        let i = SendDlgItemMessageW(hwnd, id, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
        if i < 0 {
            return None;
        }
        Some(SendDlgItemMessageW(hwnd, id, CB_GETITEMDATA, WPARAM(i as usize), LPARAM(0)).0 as usize)
    }
}

pub fn message(hwnd: HWND, text: &str, caption: &str, flags: MESSAGEBOX_STYLE) -> i32 {
    let t = to_wide(text);
    let c = to_wide(caption);
    unsafe { MessageBoxW(Some(hwnd), PCWSTR(t.as_ptr()), PCWSTR(c.as_ptr()), flags).0 }
}

/// Gives the dialog the app icon in its title bar and Alt+Tab. Returns the
/// icons, which the caller destroys with `destroy_icons` once it is closed.
pub fn set_icons(hwnd: HWND, hinst: HINSTANCE) -> Vec<HICON> {
    let mut icons = Vec::new();
    unsafe {
        for (which, large) in [(ICON_SMALL, false), (ICON_BIG, true)] {
            if let Ok(icon) = res::load_app_icon(hinst, large) {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(icon.0 as isize)));
                icons.push(icon);
            }
        }
    }
    icons
}

pub fn destroy_icons(icons: &mut Vec<HICON>) {
    for icon in icons.drain(..) {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
}
