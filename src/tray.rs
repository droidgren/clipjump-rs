//! Notification-area icon and its menu (PLAN.md §4).
//!
//! Uses a `uID`, not a GUID: a GUID is tied to the exe path, which breaks
//! portability. The icon is re-added when Explorer restarts (TaskbarCreated).

use windows::Win32::Foundation::{HINSTANCE, HWND, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetSystemMetrics, HICON, MF_SEPARATOR, MF_STRING,
    PostMessageW, SM_MENUDROPALIGNMENT, SetForegroundWindow, SetMenuDefaultItem, TPM_LEFTALIGN, TPM_RETURNCMD,
    TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL,
};
use windows::core::PCWSTR;

use crate::app::WM_APP_TRAY;
use crate::wide::{copy_to_buf, to_wide};
use crate::{dlog, res, strings};

const TRAY_ID: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    About = 1,
    Exit = 2,
}

impl Command {
    fn from_id(id: u32) -> Option<Command> {
        match id {
            1 => Some(Command::About),
            2 => Some(Command::Exit),
            _ => None,
        }
    }
}

pub struct Tray {
    hwnd: HWND,
    hinst: HINSTANCE,
    icon: Option<HICON>,
    tip: String,
    added: bool,
}

impl Tray {
    pub fn new(hwnd: HWND, hinst: HINSTANCE) -> Tray {
        let mut t = Tray { hwnd, hinst, icon: None, tip: strings::TRAY_TIP.to_string(), added: false };
        t.reload_icon();
        t
    }

    fn reload_icon(&mut self) {
        match res::load_app_icon(self.hinst, false) {
            Ok(new) => {
                if let Some(old) = self.icon.replace(new) {
                    unsafe {
                        let _ = DestroyIcon(old);
                    }
                }
            }
            Err(e) => dlog!("LoadIconMetric failed: {e}"),
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: self.icon.unwrap_or_default(),
            ..Default::default()
        };
        copy_to_buf(&mut d.szTip, &self.tip);
        d
    }

    /// Adds the icon. Returns false if the shell isn't ready (early at logon);
    /// the caller retries, and TaskbarCreated will also trigger a re-add.
    pub fn add(&mut self) -> bool {
        let mut d = self.data();
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &d) }.as_bool() {
            dlog!("Shell_NotifyIconW(NIM_ADD) failed");
            self.added = false;
            return false;
        }
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        if !unsafe { Shell_NotifyIconW(NIM_SETVERSION, &d) }.as_bool() {
            dlog!("Shell_NotifyIconW(NIM_SETVERSION) failed");
        }
        self.added = true;
        dlog!("tray icon added");
        true
    }

    /// After Explorer restarts its icons are gone: reload the icon (the DPI may
    /// have changed too) and add it again.
    pub fn readd(&mut self) -> bool {
        self.remove();
        self.reload_icon();
        self.add()
    }

    /// Changes the tooltip; shown at once if the icon is there, and kept for
    /// later adds otherwise.
    pub fn set_tip(&mut self, tip: String) {
        if tip == self.tip {
            return;
        }
        self.tip = tip;
        if self.added && !unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data()) }.as_bool() {
            dlog!("Shell_NotifyIconW(NIM_MODIFY) failed");
        }
    }

    /// Makes sure the icon is there, e.g. when a second instance was started.
    pub fn ensure(&mut self) -> bool {
        if self.added && unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data()) }.as_bool() {
            return true;
        }
        self.add()
    }

    pub fn remove(&mut self) {
        let d = self.data();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        }
        self.added = false;
    }

    /// Shows the menu at `pt` (screen coordinates) and returns the chosen
    /// command. Runs a modal loop: don't hold app state borrowed across it.
    pub fn show_menu(hwnd: HWND, pt: POINT) -> Option<Command> {
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            let about = to_wide(strings::MENU_ABOUT);
            let exit = to_wide(strings::MENU_EXIT);
            let _ = AppendMenuW(menu, MF_STRING, Command::About as usize, PCWSTR(about.as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, Command::Exit as usize, PCWSTR(exit.as_ptr()));
            let _ = SetMenuDefaultItem(menu, Command::About as u32, 0);

            // Without this the menu doesn't close when you click elsewhere.
            let _ = SetForegroundWindow(hwnd);
            let align = if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
            let flags = align | TPM_RIGHTBUTTON | TPM_RETURNCMD;
            let id = TrackPopupMenuEx(menu, flags.0, pt.x, pt.y, hwnd, None).0 as u32;
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), Default::default());
            let _ = DestroyMenu(menu);
            Command::from_id(id)
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if self.added {
            self.remove();
        }
        if let Some(icon) = self.icon.take() {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }
}
