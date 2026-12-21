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
/// Opens the ignore list.
pub const IDC_IGNORE_LIST: i32 = 1005;
pub const IDC_TRIGGER: i32 = 1006;
pub const IDC_PRESERVE: i32 = 1007;
pub const IDC_ANCHOR: i32 = 1008;
pub const IDC_FIXED_X: i32 = 1009;
pub const IDC_FIXED_Y: i32 = 1010;
pub const IDC_DELAY: i32 = 1011;
pub const IDC_RUN_AT_LOGIN: i32 = 1012;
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
pub const IDC_IGNORE_SUMMARY: i32 = 1025;
pub const IDC_WIN_SHORTCUTS: i32 = 1026;
pub const IDC_TEXT_EDITOR: i32 = 1027;
pub const IDC_IMAGE_EDITOR: i32 = 1028;
pub const IDC_COPY_FILE_PATH_KEY: i32 = 1029;
pub const IDC_COPY_FOLDER_PATH_KEY: i32 = 1030;
pub const IDC_COPY_FILE_DATA_KEY: i32 = 1031;
pub const IDC_HOLD_CLIP_KEY: i32 = 1032;
pub const IDC_ORGANIZER_KEY: i32 = 1033;
/// The formats Z steps through: a summary, and the button that changes them.
pub const IDC_CYCLE_SUMMARY: i32 = 1034;
pub const IDC_CYCLE_FORMATS: i32 = 1035;
/// Channel 0's age limit (`max_age_days`).
pub const IDC_MAX_AGE: i32 = 1036;
pub const IDC_DISABLE_KEY: i32 = 1037;
pub const IDC_INCOGNITO_KEY: i32 = 1038;
/// Opens the Privacy dialog; and its summary.
pub const IDC_PRIVACY: i32 = 1039;
pub const IDC_PRIVACY_SUMMARY: i32 = 1040;
pub const IDC_APPEARANCE: i32 = 1043;
pub const IDC_QUICK_PASTE: i32 = 1041;
pub const IDC_QUICK_PASTE_CHANNEL: i32 = 1042;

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

/// The ignore list.
pub const IDD_IGNORE: u16 = 107;
pub const IDC_IGN_LIST: i32 = 1601;
pub const IDC_IGN_PICK: i32 = 1602;
pub const IDC_IGN_ADD_PROGRAM: i32 = 1603;
pub const IDC_IGN_ADD_CLASS: i32 = 1604;
pub const IDC_IGN_REMOVE: i32 = 1605;
pub const IDC_IGN_STATUS: i32 = 1606;

/// The Channel Organizer.
pub const IDD_ORGANIZER: u16 = 108;
pub const IDC_ORG_CHANNELS: i32 = 1701;
pub const IDC_ORG_CLIPS: i32 = 1702;
pub const IDC_ORG_NEW: i32 = 1703;
pub const IDC_ORG_RENAME: i32 = 1704;
pub const IDC_ORG_DELETE_CHANNEL: i32 = 1705;
pub const IDC_ORG_PASTE: i32 = 1706;
pub const IDC_ORG_EDIT: i32 = 1707;
pub const IDC_ORG_MOVE: i32 = 1708;
pub const IDC_ORG_CLIPS_LABEL: i32 = 1709;
pub const IDC_ORG_STATUS: i32 = 1710;
pub const IDC_ORG_UP: i32 = 1711;
pub const IDC_ORG_DOWN: i32 = 1712;
pub const IDC_ORG_COPY: i32 = 1713;
pub const IDC_ORG_DELETE: i32 = 1714;
pub const IDC_ORG_FIND: i32 = 1715;
pub const IDC_ORG_FIND_LABEL: i32 = 1716;

/// The formats Z steps through in paste mode.
pub const IDD_CYCLE: u16 = 109;
pub const IDC_CYC_LIST: i32 = 1801;
pub const IDC_CYC_UP: i32 = 1802;
pub const IDC_CYC_DOWN: i32 = 1803;
pub const IDC_CYC_ABOUT: i32 = 1804;

/// `MAKEINTRESOURCEW`.
pub fn int_resource(id: u16) -> PCWSTR {
    PCWSTR(id as usize as *const u16)
}

/// The app icon at the system's small or large icon size, for the current DPI.
/// The caller owns the icon and must `DestroyIcon` it.
pub fn load_app_icon(hinst: HINSTANCE, large: bool) -> windows::core::Result<HICON> {
    unsafe { LoadIconMetric(Some(hinst), int_resource(IDI_APP), if large { LIM_LARGE } else { LIM_SMALL }) }
}

/// A channel's limits (the Organizer).
pub const IDD_LIMITS: u16 = 110;
pub const IDC_LIM_PROMPT: i32 = 1901;
pub const IDC_LIM_CLIPS: i32 = 1902;
pub const IDC_LIM_DAYS: i32 = 1903;
pub const IDC_LIM_NOTE: i32 = 1904;

/// The Privacy dialog (from Settings).
pub const IDD_PRIVACY: u16 = 111;
/// Several lines of text (New clip); the same control ids as `IDD_TAGS`.
pub const IDD_TEXT: u16 = 112;
pub const IDC_PRV_KEEP_SESSION: i32 = 2001;
pub const IDC_PRV_PATTERNS: i32 = 2002;
pub const IDC_PRV_CARDS: i32 = 2003;
pub const IDC_PRV_SENSITIVE: i32 = 2004;
pub const IDC_PRV_MINUTES: i32 = 2005;
pub const IDC_PRV_PRIVATE: i32 = 2006;
pub const IDC_PRV_SENSITIVE_TITLES: i32 = 2007;
pub const IDC_PRV_POPUPS: i32 = 2008;

/// The Appearance dialog (from Settings).
pub const IDD_APPEARANCE: u16 = 113;
pub const IDC_APP_THEME: i32 = 2101;
pub const IDC_APP_FONT: i32 = 2102;
pub const IDC_APP_LINES: i32 = 2103;
pub const IDC_APP_FOOTER: i32 = 2104;
pub const IDC_APP_PREVIEW_THEME: i32 = 2105;
