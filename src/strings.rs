//! English UI strings, kept in one place.

pub const APP_NAME: &str = "Clipjump Rust";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const TRAY_TIP: &str = "Clipjump Rust";

pub const MENU_ABOUT: &str = "&About Clipjump Rust";
pub const MENU_EXIT: &str = "E&xit";

pub const ALREADY_RUNNING: &str =
    "Clipjump Rust is already running.\n\nIts icon is in the notification area of the taskbar.";

pub const ABOUT_TITLE: &str = "About Clipjump Rust";
pub const ABOUT_TAGLINE: &str = "A clipboard manager for Windows.";
/// The required attribution: the NOTICE/README sentence, with the links on their own line.
pub const ABOUT_ATTRIBUTION: &str = "Clipjump Rust is an unofficial Rust port of Clipjump by Avi Aryan. \
Not affiliated with or endorsed by the original author.\n\
Clipjump: <a href=\"https://github.com/aviaryan/Clipjump\">github.com/aviaryan/Clipjump</a> \u{00B7} \
<a href=\"http://clipjump.sourceforge.net\">clipjump.sourceforge.net</a>";
pub const ABOUT_LICENSE: &str = "Licensed under the Apache License 2.0.";
pub const ABOUT_DETAILS_SHOW: &str = "Show file locations";
pub const ABOUT_DETAILS_HIDE: &str = "Hide file locations";

pub const MODE_PORTABLE: &str = "portable (next to the exe)";
pub const MODE_APPDATA: &str = "per-user (%APPDATA%)";
pub const MODE_OVERRIDE: &str = "set by --data";

pub const ERR_TITLE: &str = "Clipjump Rust - error";

pub const USAGE: &str = "Usage: clipjump-rs.exe [--debug] [--data <folder>]\n\n\
--debug          write a log file to the data folder\n\
--data <folder>  keep settings and data in <folder>";
