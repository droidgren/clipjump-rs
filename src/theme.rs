//! Light and dark (PLAN.md decision 25).
//!
//! `[appearance] theme` is "system", "light" or "dark"; "system" follows
//! Windows' app mode (`AppsUseLightTheme`) and changes with it
//! (`WM_SETTINGCHANGE` "ImmersiveColorSet").
//!
//! What we draw ourselves (the preview, the toasts, the prompts and the
//! search box) has a palette for each. Dialogs get a dark title bar
//! (`DWMWA_USE_IMMERSIVE_DARK_MODE`) and dark list views
//! (`SetWindowTheme(L"DarkMode_Explorer")` and dark colors); their other
//! controls stay light, because the calls that would darken them aren't
//! documented. Menus, message boxes and About stay light for the same reason.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, InvalidateRect};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Controls::{LVM_SETBKCOLOR, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, SetWindowTheme};
use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, EnumThreadWindows, GetClassNameW, SendMessageW};
use windows::core::{BOOL, PCWSTR, w};

/// The `[appearance] theme` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    pub fn name(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
}

/// Colors as 0xRRGGBB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: u32,
    pub border: u32,
    pub fg: u32,
    pub accent: u32,
    pub cancel: u32,
    pub delete: u32,
    pub dim: u32,
}

/// The popup's colors since M2: they read well on light and dark desktops.
pub const DARK: Palette = Palette {
    bg: 0x2B2B2B,
    border: 0x4A4A4A,
    fg: 0xF3F3F3,
    accent: 0x8CC8FF,
    cancel: 0xF2C46D,
    delete: 0xFF8A80,
    dim: 0xB4B4B4,
};

/// Each text color has a contrast of at least 4.5:1 on `bg` (tested).
pub const LIGHT: Palette = Palette {
    bg: 0xF9F9F9,
    border: 0xC4C4C4,
    fg: 0x1B1B1B,
    accent: 0x0058B0,
    cancel: 0x8A5A00,
    delete: 0xC42B1C,
    dim: 0x5C5C5C,
};

/// A dark list view's background and text.
const LIST_BG: u32 = 0x202020;
const LIST_FG: u32 = 0xF0F0F0;

static SETTING_DARK: AtomicBool = AtomicBool::new(false);
static SETTING_SYSTEM: AtomicBool = AtomicBool::new(true);
static DARK_NOW: AtomicBool = AtomicBool::new(false);

/// Sets the theme; returns whether light or dark changed.
pub fn set(theme: Theme) -> bool {
    SETTING_SYSTEM.store(theme == Theme::System, Ordering::Relaxed);
    SETTING_DARK.store(theme == Theme::Dark, Ordering::Relaxed);
    refresh()
}

/// Reads Windows' app mode again for "system"; returns whether light or
/// dark changed.
pub fn refresh() -> bool {
    let dark =
        if SETTING_SYSTEM.load(Ordering::Relaxed) { system_dark() } else { SETTING_DARK.load(Ordering::Relaxed) };
    DARK_NOW.swap(dark, Ordering::Relaxed) != dark
}

pub fn is_dark() -> bool {
    DARK_NOW.load(Ordering::Relaxed)
}

pub fn palette() -> &'static Palette {
    if is_dark() { &DARK } else { &LIGHT }
}

/// Whether Windows' apps are dark (Settings > Personalization > Colors).
/// Light where the value is missing (before Windows 10 1809).
fn system_dark() -> bool {
    let mut v = 1u32;
    let mut size = size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    r.is_ok() && v == 0
}

/// Whether a `WM_SETTINGCHANGE` is the app mode changing.
pub fn is_color_change(lparam: LPARAM) -> bool {
    if lparam.0 == 0 {
        return false;
    }
    let s = unsafe { PCWSTR(lparam.0 as *const u16).to_string() }.unwrap_or_default();
    s == "ImmersiveColorSet"
}

/// Colors a dialog: its title bar and its list views. Call it when the
/// dialog is made (`dlg::set_icons` does) and when the theme changes.
pub fn apply_dialog(hwnd: HWND) {
    let dark = is_dark();
    title_bar(hwnd, dark);
    unsafe {
        let _ = EnumChildWindows(Some(hwnd), Some(child), LPARAM(dark as isize));
    }
}

/// Every dialog of this thread again, after the theme changed.
pub fn apply_open_dialogs() {
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(top), LPARAM(0));
    }
}

unsafe extern "system" fn top(hwnd: HWND, _: LPARAM) -> BOOL {
    if class_of(hwnd) == "#32770" {
        apply_dialog(hwnd);
    }
    BOOL(1)
}

unsafe extern "system" fn child(hwnd: HWND, dark: LPARAM) -> BOOL {
    if class_of(hwnd) == "SysListView32" {
        list_view(hwnd, dark.0 != 0);
    }
    BOOL(1)
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 32];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// The dark title bar: attribute 20 since Windows 10 20H1, 19 before it.
fn title_bar(hwnd: HWND, dark: bool) {
    let v = BOOL(dark as i32);
    for attr in [20, 19] {
        let r = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(attr),
                &v as *const BOOL as *const c_void,
                size_of::<BOOL>() as u32,
            )
        };
        if r.is_ok() {
            break;
        }
    }
}

fn list_view(hwnd: HWND, dark: bool) {
    let (bg, fg) = if dark {
        (colorref(LIST_BG), colorref(LIST_FG))
    } else {
        unsafe { (COLORREF(GetSysColor(COLOR_WINDOW)), COLORREF(GetSysColor(COLOR_WINDOWTEXT))) }
    };
    unsafe {
        if dark {
            let _ = SetWindowTheme(hwnd, w!("DarkMode_Explorer"), PCWSTR::null());
        } else {
            let _ = SetWindowTheme(hwnd, PCWSTR::null(), PCWSTR::null());
        }
        for msg in [LVM_SETBKCOLOR, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR] {
            let c = if msg == LVM_SETTEXTCOLOR { fg } else { bg };
            SendMessageW(hwnd, msg, Some(WPARAM(0)), Some(LPARAM(c.0 as isize)));
        }
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

/// COLORREF is 0x00BBGGRR.
pub fn colorref(rgb: u32) -> COLORREF {
    COLORREF(((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(rgb: u32) -> f64 {
        let ch = |s: u32| {
            let c = ((rgb >> s) & 0xFF) as f64 / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn text_colors_are_readable() {
        for p in [DARK, LIGHT] {
            for c in [p.fg, p.accent, p.cancel, p.delete, p.dim] {
                assert!(contrast(c, p.bg) >= 4.5, "{c:06X} on {:06X}: {:.2}", p.bg, contrast(c, p.bg));
            }
        }
        assert!(contrast(LIST_FG, LIST_BG) >= 4.5);
    }

    #[test]
    fn setting_decides_unless_system() {
        set(Theme::Dark);
        assert!(is_dark());
        assert_eq!(palette(), &DARK);
        assert!(set(Theme::Light));
        assert!(!is_dark());
        assert!(!set(Theme::Light));
        set(Theme::System); // whatever this PC uses
    }

    #[test]
    fn helpers() {
        assert_eq!(colorref(0x112233), COLORREF(0x332211));
        assert!(!is_color_change(LPARAM(0)));
        let s: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        assert!(is_color_change(LPARAM(s.as_ptr() as isize)));
        let s: Vec<u16> = "Policy\0".encode_utf16().collect();
        assert!(!is_color_change(LPARAM(s.as_ptr() as isize)));
        assert_eq!(Theme::ALL.map(Theme::name), ["system", "light", "dark"]);
    }
}
