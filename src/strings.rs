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

/// The stored preview of an image clip: "Image, 1920 × 1080".
pub fn image_preview(width: u32, height: u32) -> String {
    format!("Image, {width} \u{00D7} {height}")
}

/// The stored preview of a file list: a count line, then one name per line.
/// When all items are in one folder, the folder goes in the count line and the
/// list has only names, so the first line reads "2 items in C:\Docs". An item
/// may be a folder; "item" is what Explorer says too.
pub fn files_preview(paths: &[String]) -> String {
    let count = if paths.len() == 1 { "1 item".to_string() } else { format!("{} items", paths.len()) };
    // The folder part, with a drive root kept as "C:\".
    let folder =
        |p: &str| p.rfind('\\').map(|i| if p[..i].ends_with(':') { p[..=i].to_string() } else { p[..i].to_string() });
    let first = paths.first().and_then(|p| folder(p));
    let mut out = count;
    match first.filter(|f| paths.iter().all(|p| folder(p).as_ref() == Some(f))) {
        Some(dir) => {
            out.push_str(" in ");
            out.push_str(&dir);
            for p in paths {
                out.push('\n');
                out.push_str(p.rsplit('\\').next().unwrap_or(p));
            }
        }
        None => {
            for p in paths {
                out.push('\n');
                out.push_str(p);
            }
        }
    }
    out
}

// Paste mode.

/// "{Default} Clip 3 of 10".
pub fn pm_header(channel: &str, k: usize, n: usize) -> String {
    format!("{{{channel}}} Clip {k} of {n}")
}

/// The header over the unrecorded clipboard: "{Default} Clipboard".
pub fn pm_header_live(channel: &str) -> String {
    format!("{{{channel}}} Clipboard")
}

pub const PM_EMPTY: &str = "No clips yet. Copy something first.\nRelease Ctrl to close.";
pub const PM_LIVE_EMPTY: &str = "The clipboard is empty.";
/// Shown instead of a clip's text when it is only spaces and line breaks.
pub const PM_BLANK: &str = "(spaces and line breaks only)";
pub const PM_MORE: &str = "\u{2026}";
pub const PM_BACKWARDS: &str = "Number keys jump to newer clips.";

/// The body for the unrecorded clipboard. Its contents are not shown: they
/// may be a password that the source app asked not to record.
pub fn pm_live_body(what: &str) -> String {
    format!("{what} that {APP_NAME} didn't record.\nRelease Ctrl to paste it as usual.")
}
pub const PM_LIVE_TEXT: &str = "Text";
pub const PM_LIVE_IMAGE: &str = "An image";
pub const PM_LIVE_FILES: &str = "Files";
pub const PM_LIVE_OTHER: &str = "Data";

pub const PM_CANCEL_TITLE: &str = "Cancel";
pub const PM_CANCEL_HINT: &str = "Release Ctrl to close without pasting.";
pub const PM_CANCEL_NEXT: &str = "Press X again to delete this clip instead.";
pub const PM_DELETE_TITLE: &str = "Delete";
pub const PM_DELETE_HINT: &str = "Release Ctrl to delete this clip.";
pub const PM_DELETE_NEXT: &str = "Press X again to cancel instead.";

pub const TOAST_CANCELLED: &str = "Cancelled";
pub const TOAST_DELETED: &str = "Clip deleted";

pub fn paste_failed_toast(err: &str) -> String {
    format!("{APP_NAME} could not paste:\n{err}")
}

/// The line under the paste-mode header, if any: "Fixed · Tags: a b ·
/// Format: Sentence case".
pub fn pm_details(fixed: bool, tags: &str, format: Option<&str>) -> Option<String> {
    let mut parts = Vec::new();
    if fixed {
        parts.push("Fixed".to_string());
    }
    if !tags.is_empty() {
        parts.push(format!("Tags: {tags}"));
    }
    if let Some(f) = format {
        parts.push(format!("Format: {f}"));
    }
    (!parts.is_empty()).then(|| parts.join(" \u{00B7} "))
}

pub const PM_FORMAT_CHOOSE: &str = "Release Ctrl to choose the format.";
pub const PM_FORMAT_TEXT_ONLY: &str = "Paste formats change text only: this clip is pasted as it is.";
pub const PM_FORMAT_LIVE: &str = "Paste formats don't change this entry: it is pasted as it is.";
pub const PM_FORMAT_MULTI: &str = "Enter pastes it as it is; Common Formats opens only when you release Ctrl.";
pub const PM_MULTI: &str = "Pasted. Enter pastes again; releasing Ctrl closes paste mode.";

pub const PM_HELP_TITLE: &str = "Paste mode keys, with Ctrl held";
pub const PM_HELP: &str = "Release Ctrl: paste the clip shown\n\
V / C: older / newer clip\n\
A: newest clip \u{00B7} 1\u{2013}9: jump that many \u{00B7} -: jump the other way\n\
X: cancel, then delete\n\
Z: change the paste format\n\
Space: fix the clip at its position\n\
Q: move the clip to the top\n\
S: put the clip on the clipboard\n\
E: export the clip to a file\n\
T: tag the clip\n\
Enter: paste now and stay in paste mode\n\
Shift as you release Ctrl: paste, then delete\n\
F1: hide this list";

/// After S: "{Default} Clip 3 is on the clipboard".
pub fn on_clipboard_toast(channel: &str, k: usize) -> String {
    format!("{{{channel}}} Clip {k} is on the clipboard")
}

/// After E.
pub fn exported_toast(channel: &str, k: usize, path: &str) -> String {
    format!("{{{channel}}} Clip {k} exported to\n{path}")
}

pub fn export_failed_toast(err: &str) -> String {
    format!("{APP_NAME} could not export the clip:\n{err}")
}

/// The name of an exported clip in the Documents folder, without extension.
pub fn export_name(n: u32) -> String {
    format!("{APP_NAME} export {n}")
}

pub const EXPORT_NOTHING: &str = "this clip holds nothing that can be saved to a file";

pub const TOAST_TAGS_SAVED: &str = "Tags saved";
pub const TOAST_TAGS_REMOVED: &str = "Tags removed";
pub const TOAST_BUSY: &str = "Close the open Clipjump Rust window first.";

/// The Tags dialog's prompt: "{Default} Clip 3: tags, separated by spaces:".
pub fn tags_prompt(header: &str) -> String {
    format!("{header}: tags, separated by spaces:")
}

pub const FORMAT_NONE: &str = "None";
pub const FORMAT_NONE_ABOUT: &str = "Pastes the clip as it was copied, with its formatting, unless you edit the text.";

/// Under the search field of Regex replace, when the pattern is wrong.
pub fn regex_error(err: &str) -> String {
    format!("The search text is not a valid regular expression: {err}")
}

/// Most lines of clip text a preview shows.
pub const PREVIEW_LINES: usize = 12;
/// Most characters of clip text a preview shows.
pub const PREVIEW_CHARS: usize = 250;

/// The clip text as the preview shows it: at most `PREVIEW_LINES` lines and
/// `PREVIEW_CHARS` characters, with "…" if cut short. `more`: the stored
/// preview is already a cut of a longer text.
pub fn preview_body(preview: &str, more: bool) -> String {
    if preview.trim().is_empty() {
        return PM_BLANK.to_string();
    }
    let mut out = String::new();
    let mut cut = more;
    for (i, line) in preview.split('\n').enumerate() {
        if i == PREVIEW_LINES {
            cut = true;
            break;
        }
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line.strip_suffix('\r').unwrap_or(line));
    }
    if out.chars().count() > PREVIEW_CHARS {
        out = out.chars().take(PREVIEW_CHARS).collect();
        cut = true;
    }
    if cut {
        out.truncate(out.trim_end().len());
        out.push_str(PM_MORE);
    }
    out
}

pub const MENU_ABOUT: &str = "&About Clipjump Rust";
pub const MENU_EXIT: &str = "E&xit";
pub const MENU_SETTINGS: &str = "&Settings...";
pub const MENU_EDIT_SETTINGS_FILE: &str = "&Edit settings file";
pub const MENU_RELOAD_SETTINGS: &str = "&Reload settings";
pub const MENU_OPEN_DATA_FOLDER: &str = "Open &data folder";
pub const MENU_RUN_AT_STARTUP: &str = "Run at &startup";
pub const MENU_DISABLE: &str = "&Disable";

/// The tray tooltip while disabled.
pub fn tray_tip_disabled(channel: &str, n: usize) -> String {
    format!("{} (disabled)", tray_tip(channel, n))
}

pub const TOAST_DISABLED: &str = "Clipjump Rust is disabled.\nCopies aren't recorded and Ctrl+V pastes as usual.";
pub const TOAST_ENABLED: &str = "Clipjump Rust is enabled again.";

// Settings.

pub const TOAST_SETTINGS_RELOADED: &str = "Settings reloaded";

/// After a reload that found errors: nothing was applied. `first` is the first
/// problem ("line 3: ..."), `more` how many others there are.
pub fn settings_rejected_toast(first: &str, more: usize) -> String {
    format!("Settings file, {first}{}\nThe previous settings stay in effect.", more_problems(more))
}

/// At startup, with errors: the wrong values keep their defaults, or all of
/// them if the file couldn't be read (`all`).
pub fn settings_defaults_toast(first: &str, more: usize, all: bool) -> String {
    let what = match (all, more) {
        (true, _) => "All settings are at their defaults.",
        (false, 0) => "That setting keeps its default.",
        (false, _) => "Those settings keep their defaults.",
    };
    format!("Settings file, {first}{}\n{what}", more_problems(more))
}

/// Settings applied, but some keys are unknown and were ignored.
pub fn settings_warning_toast(first: &str, more: usize) -> String {
    format!("Settings file, {first}{}", more_problems(more))
}

fn more_problems(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => " (and 1 more problem)".into(),
        n => format!(" (and {n} more problems)"),
    }
}

pub fn settings_save_failed(err: &str) -> String {
    format!("{APP_NAME} could not save its settings:\n{err}")
}

pub fn startup_failed_toast(err: &str) -> String {
    format!("{APP_NAME} could not change Run at startup:\n{err}")
}

pub fn open_failed_toast(what: &str, err: &str) -> String {
    format!("{APP_NAME} could not open {what}:\n{err}")
}

pub const SETTINGS_TITLE: &str = "Clipjump Rust Settings";
pub const ANCHOR_MOUSE: &str = "By the mouse";
pub const ANCHOR_CARET: &str = "Below the text cursor";
pub const ANCHOR_FIXED: &str = "At a fixed position";

/// The dialog asks before a lower limit deletes clips.
pub fn confirm_trim(clips: usize, limit: u32) -> String {
    let n = clips - limit as usize;
    let which = if n == 1 { "the oldest clip".to_string() } else { format!("the {n} oldest clips") };
    format!(
        "There are {} now. Keeping at most {limit} deletes {which}.\n\nDelete them and save the settings?",
        clip_count(clips)
    )
}

/// A value in the dialog that isn't allowed; `what` names the field.
pub fn invalid_field(what: &str, err: &str) -> String {
    format!("{what} {err}.")
}

pub const FIELD_MAX_CLIPS: &str = "The number of clips to keep";
pub const FIELD_DELAY: &str = "The preview delay";
pub const FIELD_X: &str = "The preview's X position";
pub const FIELD_Y: &str = "The preview's Y position";
pub const FIELD_IGNORE_APPS: &str = "The list of programs";
/// The Settings dialog's default format list: "None" first.
pub const DEFAULT_FORMAT_NONE: &str = "None (as copied)";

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

    #[test]
    fn file_and_image_previews() {
        let v = |p: &[&str]| files_preview(&p.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(v(&[r"C:\Docs\a.txt", r"C:\Docs\b"]), "2 items in C:\\Docs\na.txt\nb");
        assert_eq!(v(&[r"C:\a.txt"]), "1 item in C:\\\na.txt");
        assert_eq!(v(&[r"C:\x\a", r"D:\y\b"]), "2 items\nC:\\x\\a\nD:\\y\\b");
        assert_eq!(v(&[r"\\srv\share\f.txt"]), "1 item in \\\\srv\\share\nf.txt");
        assert_eq!(v(&["noslash"]), "1 item\nnoslash");
        assert_eq!(image_preview(1920, 1080), "Image, 1920 \u{00D7} 1080");
    }

    #[test]
    fn paste_mode_headers() {
        assert_eq!(pm_header("Default", 3, 10), "{Default} Clip 3 of 10");
        assert_eq!(pm_header_live("Default"), "{Default} Clipboard");
        assert!(pm_live_body(PM_LIVE_IMAGE).starts_with("An image that Clipjump Rust didn't record."));
    }

    #[test]
    fn paste_mode_details() {
        assert_eq!(pm_details(false, "", None), None);
        assert_eq!(pm_details(true, "", None).as_deref(), Some("Fixed"));
        assert_eq!(
            pm_details(true, "a b", Some("UPPERCASE")).as_deref(),
            Some("Fixed \u{00B7} Tags: a b \u{00B7} Format: UPPERCASE")
        );
        assert_eq!(on_clipboard_toast("Default", 3), "{Default} Clip 3 is on the clipboard");
        assert_eq!(export_name(2), "Clipjump Rust export 2");
    }

    #[test]
    fn preview_body_short_text_is_unchanged() {
        assert_eq!(preview_body("hello", false), "hello");
        assert_eq!(preview_body("a\r\nb\r\n", false), "a\nb\n");
        assert_eq!(preview_body("hello", true), "hello\u{2026}");
    }

    #[test]
    fn preview_body_blank() {
        assert_eq!(preview_body(" \r\n\t ", false), PM_BLANK);
        assert_eq!(preview_body("", true), PM_BLANK);
    }

    #[test]
    fn preview_body_limits_lines_and_chars() {
        let many: String = (0..30).map(|i| format!("line {i}\n")).collect();
        let b = preview_body(&many, false);
        assert_eq!(b.lines().count(), PREVIEW_LINES);
        assert!(b.ends_with("line 11\u{2026}"), "{b}");

        let long = "\u{e9}".repeat(PREVIEW_CHARS + 10);
        let b = preview_body(&long, false);
        assert_eq!(b.chars().count(), PREVIEW_CHARS + 1);
        assert!(b.ends_with('\u{2026}'));

        // A cut right after spaces doesn't leave them before the ellipsis.
        let spaced = format!("{}{}", "x".repeat(PREVIEW_CHARS - 2), "     tail");
        assert!(preview_body(&spaced, false).ends_with("x\u{2026}"));
    }
}
