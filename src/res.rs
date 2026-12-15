//! Resource IDs. Must match res/clipjump-rs.rc.in.

use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::UI::Controls::{LIM_LARGE, LIM_SMALL, LoadIconMetric};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::PCWSTR;

pub const IDI_APP: u16 = 1;

/// The Settings dialog and its controls.
pub const IDD_SETTINGS: u16 = 101;
pub const IDC_MAX_CLIPS: i32 = 1001;
pub const IDC_STORE_DUPLICATES: i32 = 1002;
pub const IDC_COPY_TOAST: i32 = 1003;
pub const IDC_COPY_BEEP: i32 = 1004;
pub const IDC_IGNORE_APPS: i32 = 1005;
pub const IDC_TRIGGER: i32 = 1006;
pub const IDC_PRESERVE: i32 = 1007;
pub const IDC_ANCHOR: i32 = 1008;
pub const IDC_FIXED_X: i32 = 1009;
pub const IDC_FIXED_Y: i32 = 1010;
pub const IDC_DELAY: i32 = 1011;
pub const IDC_RUN_AT_LOGIN: i32 = 1012;
pub const IDC_EDIT_FILE: i32 = 1013;
pub const IDC_X_LABEL: i32 = 1014;
pub const IDC_Y_LABEL: i32 = 1015;

/// `MAKEINTRESOURCEW`.
pub fn int_resource(id: u16) -> PCWSTR {
    PCWSTR(id as usize as *const u16)
}

/// The app icon at the system's small or large icon size, for the current DPI.
/// The caller owns the icon and must `DestroyIcon` it.
pub fn load_app_icon(hinst: HINSTANCE, large: bool) -> windows::core::Result<HICON> {
    unsafe { LoadIconMetric(Some(hinst), int_resource(IDI_APP), if large { LIM_LARGE } else { LIM_SMALL }) }
}
