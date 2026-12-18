//! Notification-area icon and its menu (PLAN.md §4).
//!
//! Uses a `uID`, not a GUID: a GUID is tied to the exe path, which breaks
//! portability. The icon is re-added when Explorer restarts (TaskbarCreated).
//! While Clipjump Rust is disabled or a one-time stop is on, the icon is a grey
//! copy of the normal one (the original's "no monitoring" icon), made at run
//! time so it matches the icon size for the current DPI.

use std::ffi::c_void;

use windows::Win32::Foundation::{HINSTANCE, HWND, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetIconInfo, GetSystemMetrics, HICON,
    ICONINFO, MENU_ITEM_FLAGS, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, PostMessageW, SM_MENUDROPALIGNMENT,
    SetForegroundWindow, SetMenuDefaultItem, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON,
    TrackPopupMenuEx, WM_NULL,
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
    Settings = 3,
    OpenDataFolder = 6,
    RunAtStartup = 7,
    ToggleEnabled = 8,
    ActionMode = 9,
    History = 10,
    ToggleIncognito = 11,
    Organizer = 12,
    CheckUpdates = 13,
    ClearHistory = 14,
    DeleteAllClips = 15,
    /// Maintenance: `VACUUM`.
    Compact = 16,
    Backup = 17,
    Restore = 18,
}

impl Command {
    const ALL: [Command; 16] = [
        Command::About,
        Command::Exit,
        Command::Settings,
        Command::OpenDataFolder,
        Command::RunAtStartup,
        Command::ToggleEnabled,
        Command::ActionMode,
        Command::History,
        Command::ToggleIncognito,
        Command::Organizer,
        Command::CheckUpdates,
        Command::ClearHistory,
        Command::DeleteAllClips,
        Command::Compact,
        Command::Backup,
        Command::Restore,
    ];

    pub fn from_id(id: u32) -> Option<Command> {
        Command::ALL.into_iter().find(|c| *c as u32 == id)
    }
}

/// What the menu shows checked, and the hotkeys that do what its items do.
#[derive(Debug, Clone, Default)]
pub struct MenuState {
    pub enabled: bool,
    pub run_at_login: bool,
    pub incognito: bool,
    pub action_mode_key: Option<String>,
    pub history_key: Option<String>,
    pub organizer_key: Option<String>,
    pub incognito_key: Option<String>,
    pub disable_key: Option<String>,
}

pub struct Tray {
    hwnd: HWND,
    hinst: HINSTANCE,
    icon: Option<HICON>,
    grey: Option<HICON>,
    /// Not recording copies: disabled, or a one-time stop.
    paused: bool,
    tip: String,
    added: bool,
}

impl Tray {
    pub fn new(hwnd: HWND, hinst: HINSTANCE) -> Tray {
        let mut t = Tray {
            hwnd,
            hinst,
            icon: None,
            grey: None,
            paused: false,
            tip: strings::TRAY_TIP.to_string(),
            added: false,
        };
        t.reload_icon();
        t
    }

    fn reload_icon(&mut self) {
        match res::load_app_icon(self.hinst, false) {
            Ok(new) => {
                let grey = grey_icon(new).inspect_err(|e| dlog!("grey tray icon: {e}")).ok();
                for old in [self.icon.replace(new), std::mem::replace(&mut self.grey, grey)].into_iter().flatten() {
                    unsafe {
                        let _ = DestroyIcon(old);
                    }
                }
            }
            Err(e) => dlog!("LoadIconMetric failed: {e}"),
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let icon = if self.paused { self.grey.or(self.icon) } else { self.icon };
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: icon.unwrap_or_default(),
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

    fn modify(&self) {
        if self.added && !unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data()) }.as_bool() {
            dlog!("Shell_NotifyIconW(NIM_MODIFY) failed");
        }
    }

    /// Changes the tooltip; shown at once if the icon is there, and kept for
    /// later adds otherwise.
    pub fn set_tip(&mut self, tip: String) {
        if tip != self.tip {
            self.tip = tip;
            self.modify();
        }
    }

    /// Shows the grey icon while copies aren't recorded.
    pub fn set_paused(&mut self, paused: bool) {
        if paused != self.paused {
            self.paused = paused;
            self.modify();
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
    pub fn show_menu(hwnd: HWND, pt: POINT, state: MenuState) -> Option<Command> {
        let check = |on: bool| if on { MF_CHECKED } else { MENU_ITEM_FLAGS(0) };
        let with_key = |item: &str, key: &Option<String>| strings::menu_with_key(item, key.as_deref());
        let items: [Option<(Command, String, MENU_ITEM_FLAGS)>; 18] = [
            Some((
                Command::ActionMode,
                with_key(strings::MENU_ACTION_MODE, &state.action_mode_key),
                MENU_ITEM_FLAGS(0),
            )),
            Some((Command::History, with_key(strings::MENU_HISTORY, &state.history_key), MENU_ITEM_FLAGS(0))),
            Some((Command::Organizer, with_key(strings::MENU_ORGANIZER, &state.organizer_key), MENU_ITEM_FLAGS(0))),
            None,
            Some((Command::Settings, strings::MENU_SETTINGS.into(), MENU_ITEM_FLAGS(0))),
            Some((Command::OpenDataFolder, strings::MENU_OPEN_DATA_FOLDER.into(), MENU_ITEM_FLAGS(0))),
            None,
            Some((Command::RunAtStartup, strings::MENU_RUN_AT_STARTUP.into(), check(state.run_at_login))),
            Some((
                Command::ToggleIncognito,
                with_key(strings::MENU_INCOGNITO, &state.incognito_key),
                check(state.incognito),
            )),
            Some((Command::ToggleEnabled, with_key(strings::MENU_DISABLE, &state.disable_key), check(!state.enabled))),
            None,
            Some((Command::ClearHistory, strings::MENU_CLEAR_HISTORY.into(), MENU_ITEM_FLAGS(0))),
            Some((Command::DeleteAllClips, strings::MENU_DELETE_ALL_CLIPS.into(), MENU_ITEM_FLAGS(0))),
            None,
            Some((Command::CheckUpdates, strings::MENU_CHECK_UPDATES.into(), MENU_ITEM_FLAGS(0))),
            Some((Command::About, strings::MENU_ABOUT.into(), MENU_ITEM_FLAGS(0))),
            None,
            Some((Command::Exit, strings::MENU_EXIT.into(), MENU_ITEM_FLAGS(0))),
        ];
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for item in items {
                match item {
                    Some((cmd, text, flags)) => {
                        let text = to_wide(&text);
                        let _ = AppendMenuW(menu, MF_STRING | flags, cmd as usize, PCWSTR(text.as_ptr()));
                        // Maintenance follows Delete all clips, as a submenu.
                        if cmd == Command::DeleteAllClips
                            && let Ok(sub) = CreatePopupMenu()
                        {
                            for (c, t) in [
                                (Command::Compact, strings::MENU_COMPACT),
                                (Command::Backup, strings::MENU_BACKUP),
                                (Command::Restore, strings::MENU_RESTORE),
                            ] {
                                let t = to_wide(t);
                                let _ = AppendMenuW(sub, MF_STRING, c as usize, PCWSTR(t.as_ptr()));
                            }
                            let t = to_wide(strings::MENU_MAINTENANCE);
                            // The menu owns the submenu: DestroyMenu frees both.
                            let _ = AppendMenuW(menu, MF_STRING | MF_POPUP, sub.0 as usize, PCWSTR(t.as_ptr()));
                        }
                    }
                    None => {
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                    }
                }
            }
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
        for icon in [self.icon.take(), self.grey.take()].into_iter().flatten() {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }
}

/// Turns 32-bit BGRA pixels grey (luminance), keeping alpha. Works the same
/// for straight and premultiplied alpha.
fn grey_out(bgra: &mut [u8]) {
    for p in bgra.as_chunks_mut::<4>().0 {
        let y = (p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77 + 128) >> 8;
        let y = y.min(255) as u8;
        p[0] = y;
        p[1] = y;
        p[2] = y;
    }
}

/// A grey copy of `icon`. The caller owns it.
fn grey_icon(icon: HICON) -> Result<HICON, String> {
    unsafe {
        let mut ii = ICONINFO::default();
        GetIconInfo(icon, &mut ii).map_err(|e| e.to_string())?;
        let delete = |b: HBITMAP| {
            if !b.is_invalid() {
                let _ = DeleteObject(HGDIOBJ::from(b));
            }
        };
        let result = (|| {
            let mut bm = BITMAP::default();
            if GetObjectW(
                HGDIOBJ::from(ii.hbmColor),
                size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut _ as *mut c_void),
            ) == 0
            {
                return Err("the icon has no color bitmap".to_string());
            }
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(None);
            let mut info = bmi;
            let lines =
                GetDIBits(dc, ii.hbmColor, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            if lines == 0 {
                return Err("GetDIBits failed".to_string());
            }
            grey_out(&mut pixels);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).map_err(|e| e.to_string())?;
            if bits.is_null() {
                delete(color);
                return Err("CreateDIBSection failed".to_string());
            }
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
            let out = ICONINFO { fIcon: true.into(), hbmMask: ii.hbmMask, hbmColor: color, ..Default::default() };
            let r = CreateIconIndirect(&out).map_err(|e| e.to_string());
            delete(color);
            r
        })();
        delete(ii.hbmColor);
        delete(ii.hbmMask);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grey_keeps_alpha() {
        let mut p = [255, 0, 0, 200, 0, 0, 255, 255, 10, 10, 10, 0];
        grey_out(&mut p);
        assert_eq!(p, [29, 29, 29, 200, 77, 77, 77, 255, 10, 10, 10, 0]);
        let mut white = [255, 255, 255, 255];
        grey_out(&mut white);
        assert_eq!(white, [255; 4]);
    }

    #[test]
    fn command_ids_round_trip() {
        for c in Command::ALL {
            assert_eq!(Command::from_id(c as u32), Some(c));
        }
        assert_eq!(Command::from_id(0), None);
    }
}
