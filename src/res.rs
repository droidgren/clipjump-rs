//! Resource IDs. Must match res/clipjump-rs.rc.in.

use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::UI::Controls::{LIM_LARGE, LIM_SMALL, LoadIconMetric};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::PCWSTR;

pub const IDI_APP: u16 = 1;

/// `MAKEINTRESOURCEW`.
pub fn int_resource(id: u16) -> PCWSTR {
    PCWSTR(id as usize as *const u16)
}

/// The app icon at the system's small or large icon size, for the current DPI.
/// The caller owns the icon and must `DestroyIcon` it.
pub fn load_app_icon(hinst: HINSTANCE, large: bool) -> windows::core::Result<HICON> {
    unsafe { LoadIconMetric(Some(hinst), int_resource(IDI_APP), if large { LIM_LARGE } else { LIM_SMALL }) }
}
