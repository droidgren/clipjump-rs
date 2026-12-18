//! Helpers for the dialogs made from templates in the `.rc` file (Settings,
//! Tags, Common Formats).

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, MapWindowPoints};
use windows::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED, CheckDlgButton, IsDlgButtonChecked};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CB_ADDSTRING, CB_GETCURSEL, CB_GETITEMDATA, CB_SETCURSEL, CB_SETITEMDATA, DestroyIcon, GetClientRect, GetDlgItem,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, HICON, ICON_BIG, ICON_SMALL, MESSAGEBOX_STYLE, MINMAXINFO,
    MessageBoxW, SWP_NOACTIVATE, SWP_NOZORDER, SendDlgItemMessageW, SendMessageW, SetDlgItemTextW, SetWindowPos,
    WM_SETICON,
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

#[cfg(test)]
pub fn is_enabled(hwnd: HWND, id: i32) -> bool {
    item(hwnd, id).is_some_and(|h| unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h) }.as_bool())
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

/// Gives the dialog the app icon in its title bar and Alt+Tab, and the
/// light or dark title bar and list views (`theme`). Every dialog calls it
/// in `WM_INITDIALOG`. Returns the icons, which the caller destroys with
/// `destroy_icons` once it is closed.
pub fn set_icons(hwnd: HWND, hinst: HINSTANCE) -> Vec<HICON> {
    crate::theme::apply_dialog(hwnd);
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

/// How a control follows the window's size (`Layout`).
pub const MOVE_X: u8 = 1;
pub const MOVE_Y: u8 = 2;
pub const GROW_X: u8 = 4;
pub const GROW_Y: u8 = 8;

/// Keeps the controls of a resizable dialog in place: each moves or grows by
/// as much as the client area has changed since `new`.
pub struct Layout {
    client: (i32, i32),
    /// The window's first size, also its smallest.
    pub min: (i32, i32),
    items: Vec<(i32, RECT, u8)>,
}

impl Layout {
    /// Takes the controls' places as they are now; call it in WM_INITDIALOG.
    pub fn new(hwnd: HWND, items: &[(i32, u8)]) -> Layout {
        let mut cr = RECT::default();
        let mut wr = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut cr);
            let _ = GetWindowRect(hwnd, &mut wr);
        }
        let items = items
            .iter()
            .filter_map(|&(id, how)| {
                let h = item(hwnd, id)?;
                let mut r = RECT::default();
                unsafe {
                    GetWindowRect(h, &mut r).ok()?;
                    let mut pts = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
                    MapWindowPoints(None, Some(hwnd), &mut pts);
                    r = RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y };
                }
                Some((id, r, how))
            })
            .collect();
        Layout { client: (cr.right, cr.bottom), min: (wr.right - wr.left, wr.bottom - wr.top), items }
    }

    /// Places the controls for a client area of `w` x `h` (WM_SIZE).
    pub fn apply(&self, hwnd: HWND, w: i32, h: i32) {
        let (dx, dy) = (w - self.client.0, h - self.client.1);
        for &(id, r, how) in &self.items {
            let Some(c) = item(hwnd, id) else { continue };
            let on = |f: u8, d: i32| if how & f != 0 { d } else { 0 };
            unsafe {
                let _ = SetWindowPos(
                    c,
                    None,
                    r.left + on(MOVE_X, dx),
                    r.top + on(MOVE_Y, dy),
                    (r.right - r.left + on(GROW_X, dx)).max(0),
                    (r.bottom - r.top + on(GROW_Y, dy)).max(0),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, true);
        }
    }

    /// WM_GETMINMAXINFO: not smaller than at first.
    pub fn limit(&self, lparam: LPARAM) {
        let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
        mmi.ptMinTrackSize = POINT { x: self.min.0, y: self.min.1 };
    }
}

pub fn destroy_icons(icons: &mut Vec<HICON>) {
    for icon in icons.drain(..) {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
}

/// After a control handled an Alt+key itself: removes the WM_SYSCHAR that
/// the key already queued, so the dialog doesn't look for an access key (and
/// beep when there is none).
pub fn drop_syschar(control: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_SYSCHAR};
    let mut msg = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut msg, Some(control), WM_SYSCHAR, WM_SYSCHAR, PM_REMOVE);
    }
}
