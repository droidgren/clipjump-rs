//! The search box of search-paste mode (PLAN.md §1.3): F in paste mode opens
//! a one-line edit box where the preview was, and the preview moves below it.
//!
//! Unlike the preview, the box takes the focus, so typing goes into it. It
//! tells the app what happens by posting `notify_msg` to the app window with
//! one of the `SB_*` codes in wParam; the app reads the text with `text`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, CreateFontIndirectW, CreateSolidBrush, DeleteObject, FillRect, GetDC, GetMonitorInfoW,
    GetTextMetricsW, HBRUSH, HDC, HFONT, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, ReleaseDC,
    SelectObject, SetBkColor, SetTextColor, TEXTMETRICW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, ES_AUTOHSCROLL, GWLP_USERDATA, GetClientRect, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, NONCLIENTMETRICSW, PostMessageW, RegisterClassExW,
    SPI_GETNONCLIENTMETRICS, SW_HIDE, SW_SHOW, SendMessageW, SetWindowLongPtrW, ShowWindow, WINDOW_STYLE, WM_ACTIVATE,
    WM_CHAR, WM_COMMAND, WM_CTLCOLOREDIT, WM_ERASEBKGND, WM_KEYDOWN, WM_SETFOCUS, WM_SETFONT, WNDCLASSEXW, WS_BORDER,
    WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};

use crate::wide::to_wide;
use crate::{foreground, strings, theme};

/// The text changed.
pub const SB_CHANGED: usize = 1;
/// Enter: paste the match shown.
pub const SB_ENTER: usize = 2;
/// Ctrl+Enter: paste it and stay.
pub const SB_MULTI: usize = 3;
/// Esc: cancel.
pub const SB_ESCAPE: usize = 4;
/// Up: the next match (older), as in the original.
pub const SB_NEXT: usize = 5;
/// Down: the previous match.
pub const SB_PREV: usize = 6;
/// Ctrl+F: back to paste mode on the match.
pub const SB_BACK: usize = 7;
/// Another window took the focus.
pub const SB_DEACTIVATED: usize = 8;

const CLASS_NAME: PCWSTR = w!("clipjump-rs.search");
const EN_CHANGE: u32 = 0x0300;
const EM_SETCUEBANNER: u32 = 0x1501;
const WA_INACTIVE: usize = 0;

/// Sizes in pixels at 96 DPI.
const WIDTH: i32 = 320;
const PAD: i32 = 5;

static NOTIFY_HWND: AtomicIsize = AtomicIsize::new(0);
static NOTIFY_MSG: AtomicU32 = AtomicU32::new(0);
/// Set while the app hides the box on purpose: losing the focus then isn't
/// a cancel.
static QUIET: AtomicBool = AtomicBool::new(false);

fn post(code: usize) {
    let h = NOTIFY_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), NOTIFY_MSG.load(Ordering::Relaxed), WPARAM(code), LPARAM(0));
        }
    }
}

pub struct SearchBox {
    hwnd: HWND,
    edit: HWND,
    font: HFONT,
    height: i32,
}

impl SearchBox {
    /// Creates the box with its top-left corner at `at` (kept on the monitor),
    /// hidden; `show` shows it and gives it the focus.
    pub fn open(hinst: HINSTANCE, notify: HWND, notify_msg: u32, at: POINT) -> Result<SearchBox, String> {
        unsafe {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                lpszClassName: CLASS_NAME,
                hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as usize as *mut c_void),
                ..Default::default()
            };
            // Fails harmlessly if already registered.
            RegisterClassExW(&wc);

            let mon = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            let work = mi.rcWork;
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let px = |v: i32| (v * dpi as i32 + 48) / 96;

            let mut ncm = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let _ = SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                ncm.cbSize,
                Some(&mut ncm as *mut _ as *mut c_void),
                0,
                dpi,
            );
            let font = CreateFontIndirectW(&ncm.lfMessageFont);
            let dc = GetDC(None);
            let old = SelectObject(dc, font.into());
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(dc, &mut tm);
            SelectObject(dc, old);
            ReleaseDC(None, dc);

            let edit_h = tm.tmHeight + px(2);
            let (w, h) = (px(WIDTH).min(work.right - work.left), edit_h + 2 * px(PAD) + 2);
            let x = at.x.clamp(work.left, (work.right - w).max(work.left));
            let y = at.y.clamp(work.top, (work.bottom - h).max(work.top));

            let fail = |e: windows::core::Error| {
                let _ = DeleteObject(HGDIOBJ::from(font));
                format!("cannot open the search box: {e}")
            };
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                CLASS_NAME,
                w!("Clipjump Rust search"),
                WS_POPUP | WS_BORDER,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinst),
                None,
            )
            .map_err(fail)?;
            let edit = match CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                px(PAD),
                px(PAD),
                w - 2 - 2 * px(PAD),
                edit_h,
                Some(hwnd),
                None,
                Some(hinst),
                None,
            ) {
                Ok(e) => e,
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    return Err(fail(e));
                }
            };
            SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            let cue = to_wide(strings::SEARCH_CUE);
            SendMessageW(edit, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
            let _ = SetWindowSubclass(edit, Some(edit_proc), 1, 0);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, edit.0 as isize);
            NOTIFY_HWND.store(notify.0 as isize, Ordering::Relaxed);
            NOTIFY_MSG.store(notify_msg, Ordering::Relaxed);
            Ok(SearchBox { hwnd, edit, font, height: h })
        }
    }

    /// The point just below the box's left edge, where the preview goes.
    pub fn below(&self) -> POINT {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut r);
        }
        POINT { x: r.left, y: r.top + self.height }
    }

    pub fn text(&self) -> String {
        unsafe {
            let len = GetWindowTextLengthW(self.edit).max(0) as usize;
            let mut buf = vec![0u16; len + 1];
            let n = GetWindowTextW(self.edit, &mut buf).max(0) as usize;
            String::from_utf16_lossy(&buf[..n.min(len)])
        }
    }

    /// Shows the box and gives it the focus, taking it from the program in
    /// front.
    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            foreground::bring_to_front(self.hwnd);
            let _ = SetFocus(Some(self.edit));
        }
        QUIET.store(false, Ordering::Relaxed);
    }

    /// Hides the box for a moment (multi-paste), without that counting as a
    /// cancel.
    pub fn hide(&self) {
        QUIET.store(true, Ordering::Relaxed);
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

impl Drop for SearchBox {
    fn drop(&mut self) {
        // Closing takes the focus away: not a message for the app any more.
        NOTIFY_HWND.store(0, Ordering::Relaxed);
        QUIET.store(false, Ordering::Relaxed);
        unsafe {
            let _ = RemoveWindowSubclass(self.edit, Some(edit_proc), 1);
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteObject(HGDIOBJ::from(self.font));
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if wparam.0 & 0xFFFF == WA_INACTIVE && !QUIET.load(Ordering::Relaxed) {
                post(SB_DEACTIVATED);
            }
            LRESULT(0)
        }
        WM_SETFOCUS => {
            let edit = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
            if edit != 0 {
                unsafe {
                    let _ = SetFocus(Some(HWND(edit as *mut _)));
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            if ((wparam.0 >> 16) & 0xFFFF) as u32 == EN_CHANGE {
                post(SB_CHANGED);
            }
            LRESULT(0)
        }
        // Dark mode: the box and its edit in the popup's dark colors.
        WM_CTLCOLOREDIT if theme::popups_dark() => {
            let p = theme::palette();
            let dc = HDC(wparam.0 as *mut c_void);
            unsafe {
                SetTextColor(dc, theme::colorref(p.fg));
                SetBkColor(dc, theme::colorref(p.bg));
            }
            LRESULT(dark_brush().0 as isize)
        }
        WM_ERASEBKGND if theme::popups_dark() => {
            let dc = HDC(wparam.0 as *mut c_void);
            let mut r = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut r);
                FillRect(dc, &r, dark_brush());
            }
            LRESULT(1)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The dark background brush, made once and kept for the life of the process.
fn dark_brush() -> HBRUSH {
    static BRUSH: AtomicIsize = AtomicIsize::new(0);
    let mut b = BRUSH.load(Ordering::Relaxed);
    if b == 0 {
        b = unsafe { CreateSolidBrush(theme::colorref(theme::DARK.bg)) }.0 as isize;
        BRUSH.store(b, Ordering::Relaxed);
    }
    HBRUSH(b as *mut c_void)
}

/// The edit control: the keys that steer search-paste mode.
unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_KEYDOWN => {
            let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            let code = match wparam.0 as u16 {
                k if k == VK_RETURN.0 => Some(if ctrl { SB_MULTI } else { SB_ENTER }),
                k if k == VK_ESCAPE.0 => Some(SB_ESCAPE),
                k if k == VK_UP.0 => Some(SB_NEXT),
                k if k == VK_DOWN.0 => Some(SB_PREV),
                0x46 if ctrl => Some(SB_BACK),
                _ => None,
            };
            if let Some(c) = code {
                post(c);
                return LRESULT(0);
            }
        }
        // The characters those keys make: the edit control would beep.
        WM_CHAR if matches!(wparam.0, 0x0D | 0x0A | 0x1B | 0x06) => return LRESULT(0),
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
