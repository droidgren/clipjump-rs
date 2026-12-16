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
pub const IDC_DEFAULT_FORMAT: i32 = 1016;
pub const IDC_REVERT_FORMAT: i32 = 1017;
pub const IDC_ACTION_MODE_KEY: i32 = 1018;
pub const IDC_PITSWAP_KEY: i32 = 1019;
pub const IDC_ONE_TIME_STOP_KEY: i32 = 1020;
pub const IDC_KEEP_DAYS: i32 = 1021;
pub const IDC_STORE_IMAGES: i32 = 1022;
pub const IDC_CLOSE_AFTER_PASTE: i32 = 1023;
pub const IDC_HISTORY_KEY: i32 = 1024;

/// The one-line input dialog (Tags, Rename channel).
pub const IDD_TAGS: u16 = 102;
pub const IDC_TAGS_PROMPT: i32 = 1101;
pub const IDC_TAGS: i32 = 1102;

/// The Common Formats dialog.
pub const IDD_FORMATS: u16 = 103;
pub const IDC_FMT_LIST: i32 = 1201;
pub const IDC_FMT_TEXT: i32 = 1202;
pub const IDC_FMT_ABOUT: i32 = 1203;
pub const IDC_FMT_SEARCH: i32 = 1204;
pub const IDC_FMT_SEARCH_LABEL: i32 = 1205;
pub const IDC_FMT_APPLY: i32 = 1206;
pub const IDC_FMT_REPLACE_LABEL: i32 = 1207;
pub const IDC_FMT_REPLACE: i32 = 1208;

/// The channel chooser (Move, Copy).
pub const IDD_CHANNEL: u16 = 104;
pub const IDC_CH_PROMPT: i32 = 1301;
pub const IDC_CH_LIST: i32 = 1302;

/// The History window.
pub const IDD_HISTORY: u16 = 105;
pub const IDC_HIS_SEARCH: i32 = 1401;
pub const IDC_HIS_LIST: i32 = 1402;
pub const IDC_HIS_STATUS: i32 = 1403;
pub const IDC_HIS_PASTE: i32 = 1404;
pub const IDC_HIS_DELETE: i32 = 1405;
pub const IDC_HIS_CLEAR: i32 = 1406;

/// The preview of a History entry.
pub const IDD_PREVIEW: u16 = 106;
pub const IDC_PV_TEXT: i32 = 1501;
pub const IDC_PV_IMAGE: i32 = 1502;
pub const IDC_PV_FIND_LABEL: i32 = 1503;
pub const IDC_PV_FIND: i32 = 1504;
pub const IDC_PV_COPY: i32 = 1505;

/// `MAKEINTRESOURCEW`.
pub fn int_resource(id: u16) -> PCWSTR {
    PCWSTR(id as usize as *const u16)
}

/// The app icon at the system's small or large icon size, for the current DPI.
/// The caller owns the icon and must `DestroyIcon` it.
pub fn load_app_icon(hinst: HINSTANCE, large: bool) -> windows::core::Result<HICON> {
    unsafe { LoadIconMetric(Some(hinst), int_resource(IDI_APP), if large { LIM_LARGE } else { LIM_SMALL }) }
}
