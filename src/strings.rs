//! English UI strings, kept in one place.

pub const APP_NAME: &str = "Clipjump Rust";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const TRAY_TIP: &str = "Clipjump Rust";

/// "1 clip", "3 clips".
pub fn clip_count(n: usize) -> String {
    if n == 1 { "1 clip".into() } else { format!("{n} clips") }
}

/// The tray tooltip: "Clipjump Rust {Default} — 3 clips".
pub fn tray_tip(channel: &str, n: usize) -> String {
    format!("{TRAY_TIP} {{{channel}}} \u{2014} {}", clip_count(n))
}

/// The toast after a copy is recorded.
pub fn copied_toast(channel: &str) -> String {
    format!("Transferred to {APP_NAME} {{{channel}}}")
}

pub fn save_failed_toast(err: &str) -> String {
    format!("{APP_NAME} could not save the clip:\n{err}")
}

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

pub const USAGE: &str = "Usage: clipjump-rs.exe [--debug] [--data <folder>] [--list]\n\n\
--debug          write a log file to the data folder\n\
--data <folder>  keep settings and data in <folder>\n\
--list           print the stored clips' details (not their contents) and exit";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_tips() {
        assert_eq!(clip_count(0), "0 clips");
        assert_eq!(clip_count(1), "1 clip");
        assert_eq!(tray_tip("Default", 3), "Clipjump Rust {Default} \u{2014} 3 clips");
        assert_eq!(copied_toast("Default"), "Transferred to Clipjump Rust {Default}");
        // The tray tooltip holds 127 characters.
        assert!(tray_tip("Default", usize::MAX).encode_utf16().count() < 128);
    }
}
