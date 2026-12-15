//! Where the text cursor (caret) of the active window is, for
//! `preview_anchor = "caret"` (PLAN.md §4).
//!
//! Classic programs (Notepad, dialogs) have a Win32 caret, which
//! `GetGUIThreadInfo` reports. Browsers, Office and Electron apps draw their
//! own, but most report it through accessibility (`OBJID_CARET`). Where
//! neither works the caller falls back to the mouse.

use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::HiDpi::{
    GetWindowDpiAwarenessContext, LogicalToPhysicalPointForPerMonitorDPI, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, OBJID_CARET,
};
use windows::core::Interface;

/// The caret of the foreground window in screen pixels, if it can be found.
pub fn rect() -> Option<RECT> {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() {
        return None;
    }
    let tid = unsafe { GetWindowThreadProcessId(fg, None) };
    let mut gti = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    if unsafe { GetGUIThreadInfo(tid, &mut gti) }.is_err() {
        return accessible(fg);
    }
    if !gti.hwndCaret.is_invalid()
        && let Some(r) = win32_caret(gti.hwndCaret, gti.rcCaret)
    {
        return Some(r);
    }
    accessible(if gti.hwndFocus.is_invalid() { fg } else { gti.hwndFocus })
}

/// `rc` is in the client coordinates of `hwnd`, in that window's own DPI
/// scaling: map it to the screen in its scaling, then to physical pixels.
fn win32_caret(hwnd: HWND, rc: RECT) -> Option<RECT> {
    let mut pts = [POINT { x: rc.left, y: rc.top }, POINT { x: rc.right, y: rc.bottom }];
    unsafe {
        let old = SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(hwnd));
        MapWindowPoints(Some(hwnd), None, &mut pts);
        if !old.is_invalid() {
            SetThreadDpiAwarenessContext(old);
        }
        for p in &mut pts {
            let _ = LogicalToPhysicalPointForPerMonitorDPI(Some(hwnd), p);
        }
    }
    let r = RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y };
    (r.bottom > r.top).then_some(r)
}

fn accessible(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut raw = std::ptr::null_mut();
        AccessibleObjectFromWindow(hwnd, OBJID_CARET.0 as u32, &IAccessible::IID, &mut raw).ok()?;
        if raw.is_null() {
            return None;
        }
        let acc = IAccessible::from_raw(raw);
        // CHILDID_SELF: the caret object itself.
        let child = VARIANT {
            Anonymous: VARIANT_0 {
                Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                    vt: VT_I4,
                    Anonymous: VARIANT_0_0_0 { lVal: 0 },
                    ..Default::default()
                }),
            },
        };
        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
        acc.accLocation(&mut x, &mut y, &mut w, &mut h, &child).ok()?;
        // Apps without a caret answer with an empty rectangle.
        (h > 0 && (x, y) != (0, 0)).then_some(RECT { left: x, top: y, right: x + w.max(1), bottom: y + h })
    }
}
