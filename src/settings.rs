//! The settings file, `clipjump-rs.toml` (PLAN.md §6), as one typed struct.
//!
//! - **Reading** is by hand over `toml_edit`, key by key: a missing key keeps
//!   its default, a wrong value is an error that names its line, and an
//!   unknown key is a warning (a misspelt key name would otherwise be ignored
//!   without a word).
//! - **Saving** edits the user's file in place: only values that changed are
//!   rewritten, and they keep the comment after them, so comments, key order
//!   and blank lines survive.
//! - The first run writes `DEFAULT_FILE`, which explains every key.
//!
//! Pure apart from `read_file`, `write_file` and `stamp`.

use std::path::Path;
use std::time::SystemTime;

use toml_edit::{Array, Document, DocumentMut, Item, Table, Value};

use crate::formats::{self, Format};
use crate::hotkey::{self, Hotkey, Modifiers, Trigger};
use crate::theme::{self, Theme};
use crate::{pastemode, popup};

/// Where the paste-mode preview appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Below and right of the mouse pointer, as in the original.
    Mouse,
    /// Below the text cursor, or by the mouse where there is none.
    Caret,
    /// At `preview_x`, `preview_y`.
    Fixed,
}

impl Anchor {
    pub const ALL: [Anchor; 3] = [Anchor::Mouse, Anchor::Caret, Anchor::Fixed];

    pub fn name(self) -> &'static str {
        match self {
            Anchor::Mouse => "mouse",
            Anchor::Caret => "caret",
            Anchor::Fixed => "fixed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    // [capture]
    /// Most clips kept in channel 0; 0 = no limit.
    pub max_clips: u32,
    /// Days a clip of channel 0 is kept (fixed clips always); 0 = no limit.
    pub max_age_days: u32,
    /// False: channel 0's clips that aren't fixed are deleted at startup (the
    /// original's `Keep_Session`).
    pub keep_session: bool,
    /// A copy its program marks as private (password managers) is never
    /// recorded.
    pub skip_private: bool,
    pub store_duplicates: bool,
    pub copy_toast: bool,
    pub copy_beep: bool,
    /// Exe file names whose copies are never recorded, and in whose windows
    /// Ctrl+V is a normal paste.
    pub ignore_apps: Vec<String>,
    /// The same for windows of these classes.
    pub ignore_classes: Vec<String>,
    /// Ctrl+C and Ctrl+X copy without recording; Win+C and Win+X copy and
    /// record (the original's `winClipjump`).
    pub win_shortcuts: bool,
    /// Regexes: a text copy that matches one is never recorded.
    pub never_record: Vec<String>,
    /// A copy that is only a payment card number is never recorded.
    pub skip_card_numbers: bool,
    /// Exe file names whose copies are kept only `sensitive_minutes` and
    /// never go into the history (password managers that don't mark them).
    pub sensitive_apps: Vec<String>,
    /// Texts: a copy made while the window in front has a title containing
    /// one (case-insensitive) is handled as one from `sensitive_apps`. For
    /// password managers in a browser, which can't mark their copies.
    pub sensitive_titles: Vec<String>,
    /// Copies made in a browser's extension popup (Bitwarden's toolbar
    /// popup, which has no title) are handled as ones from `sensitive_apps`.
    pub sensitive_browser_popups: bool,
    pub sensitive_minutes: u32,
    // [paste_mode]
    pub trigger: Trigger,
    pub preserve_position: bool,
    pub preview_delay_ms: u32,
    pub preview_anchor: Anchor,
    /// Screen position of the preview with `Anchor::Fixed`, in pixels.
    pub preview_x: i32,
    pub preview_y: i32,
    /// The paste format paste mode starts with; None = as copied.
    pub default_format: Option<Format>,
    /// Back to `default_format` after each paste.
    pub revert_format: bool,
    /// The formats Z steps through, after "none".
    pub cycle_formats: Vec<Format>,
    // [hotkeys]
    /// Opens Action Mode.
    pub action_mode_key: Option<Hotkey>,
    /// Switches to the "pit" channel and back.
    pub pitswap_key: Option<Hotkey>,
    /// Don't record the next copy.
    pub one_time_stop_key: Option<Hotkey>,
    /// Opens the History window.
    pub history_key: Option<Hotkey>,
    /// Opens the Channel Organizer.
    pub organizer_key: Option<Hotkey>,
    /// Hold clip: copy without recording, and show it.
    pub hold_clip_key: Option<Hotkey>,
    /// Copy the paths of the files selected in File Explorer.
    pub copy_file_path_key: Option<Hotkey>,
    /// Copy the path of the folder open in File Explorer.
    pub copy_folder_path_key: Option<Hotkey>,
    /// Copy the contents of the file selected in File Explorer.
    pub copy_file_data_key: Option<Hotkey>,
    /// Disable or enable Clipjump Rust.
    pub disable_key: Option<Hotkey>,
    /// Incognito on or off.
    pub incognito_key: Option<Hotkey>,
    /// Quick paste: these modifiers with 1 to 9 paste that clip at once.
    pub quick_paste: Option<Modifiers>,
    /// The channel quick paste takes clips from; None = the active one.
    pub quick_paste_channel: Option<u32>,
    // [history]
    /// Days a history entry is kept; 0 = no history.
    pub keep_days: u32,
    /// Images go into the history too (as preview-size pictures).
    pub store_images: bool,
    /// The History window closes after pasting from it.
    pub close_after_paste: bool,
    // [edit]
    /// The program that edits text clips (H in paste mode).
    pub text_editor: String,
    /// The program that edits image clips.
    pub image_editor: String,
    // [startup]
    pub run_at_login: bool,
    // [appearance]
    pub theme: Theme,
    /// The colors of what we draw ourselves (the preview, the notes, the
    /// search box); None = as `theme`.
    pub preview_theme: Option<Theme>,
    /// The preview's text size in points; 0 = Windows' message font size.
    pub preview_font_size: u32,
    /// The most lines of a clip the preview shows.
    pub preview_lines: u32,
    /// A line under the preview with the program and how long ago.
    pub preview_footer: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            max_clips: 0,
            max_age_days: 0,
            keep_session: true,
            skip_private: true,
            store_duplicates: false,
            copy_toast: true,
            copy_beep: false,
            // The original Clipjump writes every clip it shows in paste mode to
            // the clipboard; recording those would copy its history.
            ignore_apps: vec!["Clipjump.exe".into(), "Clipjump_x64.exe".into()],
            ignore_classes: Vec::new(),
            win_shortcuts: false,
            never_record: Vec::new(),
            skip_card_numbers: false,
            sensitive_apps: Vec::new(),
            sensitive_titles: Vec::new(),
            sensitive_browser_popups: false,
            sensitive_minutes: 5,
            trigger: Trigger::DEFAULT,
            preserve_position: true,
            preview_delay_ms: 0,
            preview_anchor: Anchor::Mouse,
            preview_x: 0,
            preview_y: 0,
            default_format: None,
            revert_format: false,
            // The original's format plugins, in its order.
            cycle_formats: vec![Format::Common, Format::TrimFormatting, Format::SentenceCase],
            // As in the original: only Action Mode has a hotkey.
            action_mode_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_SHIFT, vk: 0x41 }),
            pitswap_key: None,
            one_time_stop_key: None,
            history_key: None,
            organizer_key: None,
            hold_clip_key: None,
            copy_file_path_key: None,
            copy_folder_path_key: None,
            copy_file_data_key: None,
            disable_key: None,
            incognito_key: None,
            quick_paste: None,
            quick_paste_channel: None,
            // As in the original (Days_to_store, Store_Images, HisCloseOnInstaPaste).
            keep_days: 30,
            store_images: false,
            close_after_paste: true,
            // As in the original (default_editor, default_image_editor).
            text_editor: "notepad.exe".into(),
            image_editor: "mspaint.exe".into(),
            run_at_login: false,
            theme: Theme::System,
            preview_theme: None,
            preview_font_size: 0,
            preview_lines: 12,
            preview_footer: true,
        }
    }
}

impl Settings {
    /// No hotkeys at all: what a clashing hotkey falls back to when its
    /// default clashes too.
    fn none_keys() -> Settings {
        Settings {
            action_mode_key: None,
            pitswap_key: None,
            one_time_stop_key: None,
            history_key: None,
            organizer_key: None,
            hold_clip_key: None,
            copy_file_path_key: None,
            copy_folder_path_key: None,
            copy_file_data_key: None,
            disable_key: None,
            incognito_key: None,
            quick_paste: None,
            ..Settings::default()
        }
    }
}

pub const MAX_CLIPS_LIMIT: u32 = 1_000_000;
pub const MAX_DELAY_MS: u32 = 5000;
pub const MAX_COORD: i32 = 100_000;
pub const MAX_KEEP_DAYS: u32 = 36_500;
pub const MAX_SENSITIVE_MINUTES: u32 = 1440;
/// The highest channel number `quick_paste_channel` takes.
pub const MAX_CHANNEL: u32 = 999;
/// The most lines `preview_lines` takes.
pub const MAX_PREVIEW_LINES: u32 = 40;
/// The longest `never_record` pattern, in characters.
pub const MAX_PATTERN_CHARS: usize = 1000;

/// Written on the first run. Parses to `Settings::default()` (tested).
pub const DEFAULT_FILE: &str = r#"# Clipjump Rust settings.
#
# Every setting here is in the Settings dialog (tray menu), which keeps your
# comments when it saves. You can also edit this file: Clipjump Rust reloads
# it a few seconds after you save it. If a value is wrong, it names the line
# and keeps the settings it had. Delete a line to get its default back.

[capture]
# The most clips to keep in channel 0 (Default); the oldest are deleted
# first. 0 = no limit. Fixed clips are never deleted, but they count. Other
# channels have their own limits (Channel Organizer, Limits...).
max_clips = 0
# Days to keep a clip of channel 0; older ones are deleted. 0 = no limit.
max_age_days = 0
# Keep channel 0's clips when Clipjump Rust restarts. false = start with
# only its fixed clips.
keep_session = true
# Never record a copy that its program marks as private, as password
# managers do (with ExcludeClipboardContentFromMonitorProcessing or
# CanIncludeInClipboardHistory = 0). false = record such copies too.
skip_private = true
# Record a copy that is identical to the newest clip.
store_duplicates = false
# Show "Transferred to Clipjump Rust" by the mouse after each copy.
copy_toast = true
# Play a short tone after each copy, even with no Windows sound scheme.
copy_beep = false
# The ignore list: copies made in these programs (by exe file name) or in
# front of these windows (by window class) are never recorded, and Ctrl+V
# there is a normal paste. The original Clipjump is listed so that running
# both doesn't record its paste mode. Action Mode L (or "Programs to ignore"
# in the Settings dialog) opens a window that can pick a window to add.
ignore_apps = ["Clipjump.exe", "Clipjump_x64.exe"]
ignore_classes = []
# Ctrl+C and Ctrl+X copy without recording, and Win+C and Win+X copy and
# record, as the original's "Win-based shortcuts". Win+C and Win+X then no
# longer reach Windows.
win_shortcuts = false
# Text copies that match one of these patterns (regular expressions, such
# as "^sk-[A-Za-z0-9]{20,}") are never recorded, nor kept in the history.
# Case matters unless a pattern starts with (?i).
never_record = []
# Never record a copy that is only a payment card number (13 to 19 digits
# that pass the card checksum, perhaps in groups).
skip_card_numbers = false
# Copies made in these programs (by exe file name) are deleted after
# sensitive_minutes and never kept in the history: for password managers
# that don't ask clipboard tools to skip their copies.
sensitive_apps = []
# The same for copies made while the window in front has a title that
# contains one of these texts (case doesn't matter), such as "Bitwarden":
# for password managers in a browser, which can't mark their copies.
sensitive_titles = []
# The same for copies made in an extension's popup in Chrome, Edge, Brave,
# Vivaldi or Opera, such as Bitwarden's toolbar popup, which has no title.
# Other extensions' popups count too.
sensitive_browser_popups = false
sensitive_minutes = 5

[paste_mode]
# Hold Ctrl and tap this key to open paste mode: "Ctrl+" and a letter, a
# digit, F1 to F24 or Insert. C, X, A, Z, Q, S, E, T, F, H, J, F1 and 1-9
# are paste-mode keys.
trigger = "Ctrl+V"
# Start on the clip pasted last, until something new is copied.
preserve_position = true
# Milliseconds to wait before showing the preview; 0 = at once.
preview_delay_ms = 0
# Where the preview appears: "mouse", "caret" (below the text cursor, or by
# the mouse where there is none) or "fixed" (at preview_x, preview_y, in
# screen pixels).
preview_anchor = "mouse"
preview_x = 0
preview_y = 0
# The paste format to start with: "none" (paste as copied) or one of the
# names below. Z changes it in paste mode.
default_format = "none"
# Go back to the default format after each paste.
revert_format = false
# The formats Z steps through in paste mode, after "none". The names:
# "common" (Common Formats: choose any format when you paste, Regex replace
# too), "trim_formatting", "trim_whitespace", "sentence_case", "lowercase",
# "uppercase", "numbered_list", "html_list", "bbcode_list", "dehtml",
# "unhtml".
cycle_formats = ["common", "trim_formatting", "sentence_case"]

[hotkeys]
# Keys that work in any program: Ctrl, Alt, Shift or Win (at least one of
# Ctrl, Alt and Win) and a letter, a digit, F1 to F24 or Insert, such as
# "Ctrl+Shift+A". "" = no key.
# Action Mode: a menu of one-key commands (channels, PitSwap, one-time stop).
action_mode = "Ctrl+Shift+A"
# PitSwap: switch to the channel named "pit", and back.
pitswap = ""
# One-time stop: don't record the next copy.
one_time_stop = ""
# The History window: every copy of the last keep_days days, to search and
# paste again.
history = ""
# The Channel Organizer: channels and their clips, to sort and edit.
organizer = ""
# Hold clip: copy what is selected without recording it, and show it.
hold_clip = ""
# Copy the paths of the files selected in File Explorer or on the desktop.
copy_file_path = ""
# Copy the path of the folder open in File Explorer.
copy_folder_path = ""
# Copy the contents of the file selected in File Explorer: an image file as
# an image, any other file as text.
copy_file_data = ""
# Disable Clipjump Rust, or enable it again (it works while disabled).
disable = ""
# Incognito: copies aren't kept in the history while it is on.
incognito = ""
# Quick paste: hold these keys, such as "Ctrl+Alt+Shift" or "Alt+Shift",
# and press 1 to 9 to paste that clip at once, without paste mode. Not
# "Ctrl+Alt" (that is AltGr on many keyboards), and not Win.
quick_paste = ""
# The channel quick paste takes its clips from: "active" or a number.
quick_paste_channel = "active"

[history]
# Days to keep each copy in the history. 0 = no history: nothing is added,
# and what is there is deleted.
keep_days = 30
# Keep images in the history too, at preview size (up to 960 x 720).
store_images = false
# Close the History window after pasting from it.
close_after_paste = true

[edit]
# The programs that edit a clip (H in paste mode): a program name or a full
# path. The clip's file is given to it; each save changes the clip.
text_editor = "notepad.exe"
image_editor = "mspaint.exe"

[startup]
# Start Clipjump Rust when you log on to Windows.
run_at_login = false

[appearance]
# "system" (follow Windows' light or dark apps setting), "light" or "dark".
theme = "system"
# The colors of the preview, the notes by the mouse and the search box:
# "same" (as theme), "system", "light" or "dark". "dark" with theme =
# "light" gives light title bars and a dark preview.
preview_theme = "same"
# The preview's text size in points (6 to 36); 0 = Windows' text size.
preview_font_size = 0
# The most lines of a clip the preview shows (1 to 40).
preview_lines = 12
# A line under the preview: the program a clip was copied in, and when.
preview_footer = true
"#;

/// Something wrong in the file, with its line when known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: Option<usize>,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(l) => write!(f, "line {l}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// The result of reading a file.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The base settings with every valid value from the file applied.
    pub settings: Settings,
    /// Values that are wrong; they kept the base value. Sorted by line.
    pub errors: Vec<Problem>,
    /// Unknown keys and sections, which are ignored. Sorted by line.
    pub warnings: Vec<Problem>,
    /// False if the file isn't valid TOML: then nothing in it was read.
    pub parsed: bool,
}

/// One key: where it lives, how to read it into `Settings` (validating) and
/// how to write it out.
struct Field {
    section: &'static str,
    key: &'static str,
    /// Err is the end of a sentence that starts with the key name.
    read: fn(&mut Settings, &Item) -> Result<(), String>,
    write: fn(&Settings) -> Value,
}

const SECTIONS: [&str; 7] = ["capture", "paste_mode", "hotkeys", "history", "edit", "startup", "appearance"];

const FIELDS: &[Field] = &[
    Field {
        section: "capture",
        key: "max_clips",
        read: |s, i| int(i, 0, MAX_CLIPS_LIMIT as i64).map(|v| s.max_clips = v as u32),
        write: |s| Value::from(s.max_clips as i64),
    },
    Field {
        section: "capture",
        key: "max_age_days",
        read: |s, i| int(i, 0, MAX_KEEP_DAYS as i64).map(|v| s.max_age_days = v as u32),
        write: |s| Value::from(s.max_age_days as i64),
    },
    Field {
        section: "capture",
        key: "keep_session",
        read: |s, i| boolean(i).map(|v| s.keep_session = v),
        write: |s| Value::from(s.keep_session),
    },
    Field {
        section: "capture",
        key: "skip_private",
        read: |s, i| boolean(i).map(|v| s.skip_private = v),
        write: |s| Value::from(s.skip_private),
    },
    Field {
        section: "capture",
        key: "store_duplicates",
        read: |s, i| boolean(i).map(|v| s.store_duplicates = v),
        write: |s| Value::from(s.store_duplicates),
    },
    Field {
        section: "capture",
        key: "copy_toast",
        read: |s, i| boolean(i).map(|v| s.copy_toast = v),
        write: |s| Value::from(s.copy_toast),
    },
    Field {
        section: "capture",
        key: "copy_beep",
        read: |s, i| boolean(i).map(|v| s.copy_beep = v),
        write: |s| Value::from(s.copy_beep),
    },
    Field {
        section: "capture",
        key: "ignore_apps",
        read: |s, i| {
            let list = string_list(i)?;
            for app in &list {
                check_app_name(app)?;
            }
            s.ignore_apps = list;
            Ok(())
        },
        write: |s| Value::Array(s.ignore_apps.iter().map(String::as_str).collect::<Array>()),
    },
    Field {
        section: "capture",
        key: "ignore_classes",
        read: |s, i| {
            let list = string_list(i)?;
            for class in &list {
                check_class_name(class)?;
            }
            s.ignore_classes = list;
            Ok(())
        },
        write: |s| Value::Array(s.ignore_classes.iter().map(String::as_str).collect::<Array>()),
    },
    Field {
        section: "capture",
        key: "win_shortcuts",
        read: |s, i| boolean(i).map(|v| s.win_shortcuts = v),
        write: |s| Value::from(s.win_shortcuts),
    },
    Field {
        section: "capture",
        key: "never_record",
        read: |s, i| {
            let bad = || "must be a list of patterns in quotes, such as [\"^secret\"]".to_string();
            let a = i.as_array().ok_or_else(bad)?;
            let list: Vec<String> =
                a.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(bad)).collect::<Result<_, _>>()?;
            for (n, p) in list.iter().enumerate() {
                check_pattern(p).map_err(|e| format!("pattern {}: {e}", n + 1))?;
            }
            s.never_record = list;
            Ok(())
        },
        write: |s| Value::Array(s.never_record.iter().map(String::as_str).collect::<Array>()),
    },
    Field {
        section: "capture",
        key: "skip_card_numbers",
        read: |s, i| boolean(i).map(|v| s.skip_card_numbers = v),
        write: |s| Value::from(s.skip_card_numbers),
    },
    Field {
        section: "capture",
        key: "sensitive_apps",
        read: |s, i| {
            let list = string_list(i)?;
            for app in &list {
                check_app_name(app)?;
            }
            s.sensitive_apps = list;
            Ok(())
        },
        write: |s| Value::Array(s.sensitive_apps.iter().map(String::as_str).collect::<Array>()),
    },
    Field {
        section: "capture",
        key: "sensitive_titles",
        read: |s, i| {
            let list = string_list(i)?;
            for title in &list {
                check_title(title)?;
            }
            s.sensitive_titles = list;
            Ok(())
        },
        write: |s| Value::Array(s.sensitive_titles.iter().map(String::as_str).collect::<Array>()),
    },
    Field {
        section: "capture",
        key: "sensitive_browser_popups",
        read: |s, i| boolean(i).map(|v| s.sensitive_browser_popups = v),
        write: |s| Value::from(s.sensitive_browser_popups),
    },
    Field {
        section: "capture",
        key: "sensitive_minutes",
        read: |s, i| int(i, 1, MAX_SENSITIVE_MINUTES as i64).map(|v| s.sensitive_minutes = v as u32),
        write: |s| Value::from(s.sensitive_minutes as i64),
    },
    Field {
        section: "paste_mode",
        key: "trigger",
        read: |s, i| check_trigger(string(i)?).map(|v| s.trigger = v),
        write: |s| Value::from(s.trigger.to_string()),
    },
    Field {
        section: "paste_mode",
        key: "preserve_position",
        read: |s, i| boolean(i).map(|v| s.preserve_position = v),
        write: |s| Value::from(s.preserve_position),
    },
    Field {
        section: "paste_mode",
        key: "preview_delay_ms",
        read: |s, i| int(i, 0, MAX_DELAY_MS as i64).map(|v| s.preview_delay_ms = v as u32),
        write: |s| Value::from(s.preview_delay_ms as i64),
    },
    Field {
        section: "paste_mode",
        key: "preview_anchor",
        read: |s, i| {
            let name = string(i)?;
            s.preview_anchor = Anchor::ALL
                .into_iter()
                .find(|a| a.name().eq_ignore_ascii_case(name))
                .ok_or("must be \"mouse\", \"caret\" or \"fixed\"")?;
            Ok(())
        },
        write: |s| Value::from(s.preview_anchor.name()),
    },
    Field {
        section: "paste_mode",
        key: "preview_x",
        read: |s, i| int(i, -MAX_COORD as i64, MAX_COORD as i64).map(|v| s.preview_x = v as i32),
        write: |s| Value::from(s.preview_x as i64),
    },
    Field {
        section: "paste_mode",
        key: "preview_y",
        read: |s, i| int(i, -MAX_COORD as i64, MAX_COORD as i64).map(|v| s.preview_y = v as i32),
        write: |s| Value::from(s.preview_y as i64),
    },
    Field {
        section: "paste_mode",
        key: "default_format",
        read: |s, i| format_name(string(i)?).map(|v| s.default_format = v),
        write: |s| Value::from(s.default_format.map_or(formats::NONE_ID, Format::id)),
    },
    Field {
        section: "paste_mode",
        key: "revert_format",
        read: |s, i| boolean(i).map(|v| s.revert_format = v),
        write: |s| Value::from(s.revert_format),
    },
    Field {
        section: "paste_mode",
        key: "cycle_formats",
        read: |s, i| {
            let bad = || "must be a list of format names in quotes, such as [\"common\", \"uppercase\"]".to_string();
            let list = i.as_array().ok_or_else(bad)?;
            let mut out = Vec::new();
            for v in list.iter() {
                let f = format_name(v.as_str().ok_or_else(bad)?)?.ok_or("can't list \"none\": it is always first")?;
                if out.contains(&f) {
                    return Err(format!("lists \"{}\" twice", f.id()));
                }
                out.push(f);
            }
            s.cycle_formats = out;
            Ok(())
        },
        write: |s| Value::Array(s.cycle_formats.iter().map(|f| f.id()).collect::<Array>()),
    },
    Field {
        section: "hotkeys",
        key: "action_mode",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.action_mode_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.action_mode_key)),
    },
    Field {
        section: "hotkeys",
        key: "pitswap",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.pitswap_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.pitswap_key)),
    },
    Field {
        section: "hotkeys",
        key: "one_time_stop",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.one_time_stop_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.one_time_stop_key)),
    },
    Field {
        section: "hotkeys",
        key: "history",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.history_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.history_key)),
    },
    Field {
        section: "hotkeys",
        key: "organizer",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.organizer_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.organizer_key)),
    },
    Field {
        section: "hotkeys",
        key: "hold_clip",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.hold_clip_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.hold_clip_key)),
    },
    Field {
        section: "hotkeys",
        key: "copy_file_path",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.copy_file_path_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.copy_file_path_key)),
    },
    Field {
        section: "hotkeys",
        key: "copy_folder_path",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.copy_folder_path_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.copy_folder_path_key)),
    },
    Field {
        section: "hotkeys",
        key: "copy_file_data",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.copy_file_data_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.copy_file_data_key)),
    },
    Field {
        section: "hotkeys",
        key: "disable",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.disable_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.disable_key)),
    },
    Field {
        section: "hotkeys",
        key: "incognito",
        read: |s, i| check_hotkey(string(i)?).map(|v| s.incognito_key = v),
        write: |s| Value::from(hotkey::hotkey_text(s.incognito_key)),
    },
    Field {
        section: "hotkeys",
        key: "quick_paste",
        read: |s, i| Modifiers::parse(string(i)?).map(|v| s.quick_paste = v),
        write: |s| Value::from(hotkey::modifiers_text(s.quick_paste)),
    },
    Field {
        section: "hotkeys",
        key: "quick_paste_channel",
        read: |s, i| {
            let bad = || format!("must be \"active\" or a channel number from 0 to {MAX_CHANNEL}");
            s.quick_paste_channel = match (i.as_str(), i.as_integer()) {
                (Some(t), _) if t.trim().eq_ignore_ascii_case("active") => None,
                (_, Some(n)) if (0..=MAX_CHANNEL as i64).contains(&n) => Some(n as u32),
                _ => return Err(bad()),
            };
            Ok(())
        },
        write: |s| s.quick_paste_channel.map_or_else(|| Value::from("active"), |c| Value::from(c as i64)),
    },
    Field {
        section: "history",
        key: "keep_days",
        read: |s, i| int(i, 0, MAX_KEEP_DAYS as i64).map(|v| s.keep_days = v as u32),
        write: |s| Value::from(s.keep_days as i64),
    },
    Field {
        section: "history",
        key: "store_images",
        read: |s, i| boolean(i).map(|v| s.store_images = v),
        write: |s| Value::from(s.store_images),
    },
    Field {
        section: "history",
        key: "close_after_paste",
        read: |s, i| boolean(i).map(|v| s.close_after_paste = v),
        write: |s| Value::from(s.close_after_paste),
    },
    Field {
        section: "edit",
        key: "text_editor",
        read: |s, i| check_program(string(i)?).map(|v| s.text_editor = v),
        write: |s| Value::from(s.text_editor.as_str()),
    },
    Field {
        section: "edit",
        key: "image_editor",
        read: |s, i| check_program(string(i)?).map(|v| s.image_editor = v),
        write: |s| Value::from(s.image_editor.as_str()),
    },
    Field {
        section: "startup",
        key: "run_at_login",
        read: |s, i| boolean(i).map(|v| s.run_at_login = v),
        write: |s| Value::from(s.run_at_login),
    },
    Field {
        section: "appearance",
        key: "theme",
        read: |s, i| {
            let name = string(i)?;
            s.theme = Theme::ALL
                .into_iter()
                .find(|t| t.name().eq_ignore_ascii_case(name.trim()))
                .ok_or("must be \"system\", \"light\" or \"dark\"")?;
            Ok(())
        },
        write: |s| Value::from(s.theme.name()),
    },
    Field {
        section: "appearance",
        key: "preview_theme",
        read: |s, i| {
            let name = string(i)?;
            let name = name.trim();
            s.preview_theme = if name.eq_ignore_ascii_case(theme::SAME) {
                None
            } else {
                Some(
                    Theme::ALL
                        .into_iter()
                        .find(|t| t.name().eq_ignore_ascii_case(name))
                        .ok_or("must be \"same\", \"system\", \"light\" or \"dark\"")?,
                )
            };
            Ok(())
        },
        write: |s| Value::from(theme::preview_name(s.preview_theme)),
    },
    Field {
        section: "appearance",
        key: "preview_font_size",
        read: |s, i| {
            let (lo, hi) = (popup::MIN_FONT_PT as i64, popup::MAX_FONT_PT as i64);
            i.as_integer()
                .filter(|v| *v == 0 || (lo..=hi).contains(v))
                .map(|v| s.preview_font_size = v as u32)
                .ok_or_else(|| format!("must be 0 (Windows' size) or a size in points from {lo} to {hi}"))
        },
        write: |s| Value::from(s.preview_font_size as i64),
    },
    Field {
        section: "appearance",
        key: "preview_lines",
        read: |s, i| int(i, 1, MAX_PREVIEW_LINES as i64).map(|v| s.preview_lines = v as u32),
        write: |s| Value::from(s.preview_lines as i64),
    },
    Field {
        section: "appearance",
        key: "preview_footer",
        read: |s, i| boolean(i).map(|v| s.preview_footer = v),
        write: |s| Value::from(s.preview_footer),
    },
];

fn boolean(i: &Item) -> Result<bool, String> {
    i.as_bool().ok_or_else(|| "must be true or false".into())
}

fn int(i: &Item, lo: i64, hi: i64) -> Result<i64, String> {
    i.as_integer().filter(|v| (lo..=hi).contains(v)).ok_or_else(|| format!("must be a whole number from {lo} to {hi}"))
}

fn string(i: &Item) -> Result<&str, String> {
    i.as_str().ok_or_else(|| "must be text in quotes".into())
}

fn string_list(i: &Item) -> Result<Vec<String>, String> {
    let bad = || "must be a list of names in quotes, such as [\"KeePass.exe\"]".to_string();
    let a = i.as_array().ok_or_else(bad)?;
    a.iter().map(|v| v.as_str().map(|s| s.trim().to_string()).ok_or_else(bad)).collect()
}

/// A format for `default_format` or `cycle_formats`: "none" (Ok(None)) or a
/// format that needs no search text.
fn format_name(name: &str) -> Result<Option<Format>, String> {
    if name.trim().eq_ignore_ascii_case(formats::NONE_ID) {
        return Ok(None);
    }
    match Format::from_id(name) {
        Some(f) if f.cyclable() => Ok(Some(f)),
        Some(f) => Err(format!("can't be \"{}\": it needs a search text, so it is only in Common Formats", f.id())),
        None => Err(format!("has an unknown format {name:?}; the names are listed above it in the default file")),
    }
}

/// A program name for `ignore_apps`: an exe file name without a folder.
pub fn check_app_name(name: &str) -> Result<(), String> {
    let n = name.trim();
    if n.len() <= 4 || !n.to_ascii_lowercase().ends_with(".exe") || n.contains(['\\', '/', ':']) {
        return Err(format!("must hold exe file names without a folder, such as \"KeePass.exe\", not {n:?}"));
    }
    Ok(())
}

/// A window class for `ignore_classes`.
pub fn check_class_name(name: &str) -> Result<(), String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 255 || n.chars().any(char::is_control) {
        return Err(format!("must hold window class names, such as \"Notepad\", not {n:?}"));
    }
    Ok(())
}

/// A text for `sensitive_titles`: part of a window title.
pub fn check_title(title: &str) -> Result<(), String> {
    let t = title.trim();
    if t.is_empty() || t.chars().count() > 255 || t.chars().any(char::is_control) {
        return Err(format!("must hold parts of window titles, such as \"Bitwarden\", not {t:?}"));
    }
    Ok(())
}

/// A `never_record` pattern: a regular expression `regex-lite` accepts.
pub fn check_pattern(p: &str) -> Result<(), String> {
    if p.is_empty() {
        return Err("is empty, which would match every copy".into());
    }
    if p.chars().count() > MAX_PATTERN_CHARS {
        return Err(format!("is longer than {MAX_PATTERN_CHARS} characters"));
    }
    regex_lite::Regex::new(p).map(drop).map_err(|e| {
        let e = e.to_string();
        format!("is not a valid regular expression ({})", e.lines().last().unwrap_or("").trim())
    })
}

/// An editor: a program name or path, without quotes.
pub fn check_program(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() || n.contains('"') || n.chars().any(char::is_control) || n.chars().count() > 260 {
        return Err("must be a program name or a full path without quotes, such as \"notepad.exe\"".into());
    }
    Ok(n.to_string())
}

/// A trigger that parses and isn't one of the keys paste mode itself uses.
pub fn check_trigger(s: &str) -> Result<Trigger, String> {
    let t = Trigger::parse(s)?;
    if is_paste_mode_key(t.vk) {
        return Err(format!("can't be Ctrl+{}: {} is a paste-mode key", t.key_name(), t.key_name()));
    }
    Ok(t)
}

/// A hotkey that parses and isn't copy or cut, which Clipjump Rust records.
pub fn check_hotkey(s: &str) -> Result<Option<Hotkey>, String> {
    let h = Hotkey::parse(s)?;
    if let Some(h) = h
        && (h.is_ctrl_plus(0x43) || h.is_ctrl_plus(0x58))
    {
        return Err(format!("can't be {h}: that is how programs copy and cut"));
    }
    Ok(h)
}

/// The `[hotkeys]` keys with their values, in file order.
pub fn hotkeys(s: &Settings) -> [(&'static str, Option<Hotkey>); 11] {
    [
        ("action_mode", s.action_mode_key),
        ("pitswap", s.pitswap_key),
        ("one_time_stop", s.one_time_stop_key),
        ("history", s.history_key),
        ("organizer", s.organizer_key),
        ("hold_clip", s.hold_clip_key),
        ("copy_file_path", s.copy_file_path_key),
        ("copy_folder_path", s.copy_folder_path_key),
        ("copy_file_data", s.copy_file_data_key),
        ("disable", s.disable_key),
        ("incognito", s.incognito_key),
    ]
}

/// The first hotkey that clashes with the trigger or with an earlier hotkey:
/// its key name and the end of a sentence that starts with it.
pub fn hotkey_clash(s: &Settings) -> Option<(&'static str, String)> {
    let keys = hotkeys(s);
    for (i, &(name, h)) in keys.iter().enumerate() {
        let Some(h) = h else { continue };
        if h.is_ctrl_plus(s.trigger.vk) {
            return Some((name, format!("can't be {h}: that opens paste mode (trigger)")));
        }
        if s.win_shortcuts && (h.is_win_plus(0x43) || h.is_win_plus(0x58)) {
            return Some((name, format!("can't be {h}: with win_shortcuts it copies or cuts")));
        }
        if let Some((other, _)) = keys[..i].iter().find(|(_, o)| *o == Some(h)) {
            return Some((name, format!("can't be {h}: {other} has it already")));
        }
    }
    // Quick paste comes after the others in the file.
    if let Some(m) = s.quick_paste
        && let Some((other, h)) =
            keys.iter().find_map(|&(n, h)| h.filter(|h| is_quick_paste_key(m, *h)).map(|h| (n, h)))
    {
        return Some(("quick_paste", format!("can't be {m}: {h} is {other}'s key")));
    }
    None
}

/// True if `h` is one of the keys quick paste with `m` registers.
pub fn is_quick_paste_key(m: Modifiers, h: Hotkey) -> bool {
    h.mods == m.0 && (0x31..=0x39).contains(&h.vk)
}

fn clear_hotkey(s: &mut Settings, name: &str, base: &Settings) {
    match name {
        "action_mode" => s.action_mode_key = base.action_mode_key,
        "pitswap" => s.pitswap_key = base.pitswap_key,
        "history" => s.history_key = base.history_key,
        "organizer" => s.organizer_key = base.organizer_key,
        "hold_clip" => s.hold_clip_key = base.hold_clip_key,
        "copy_file_path" => s.copy_file_path_key = base.copy_file_path_key,
        "copy_folder_path" => s.copy_folder_path_key = base.copy_folder_path_key,
        "copy_file_data" => s.copy_file_data_key = base.copy_file_data_key,
        "disable" => s.disable_key = base.disable_key,
        "incognito" => s.incognito_key = base.incognito_key,
        "quick_paste" => s.quick_paste = base.quick_paste,
        _ => s.one_time_stop_key = base.one_time_stop_key,
    }
}

/// True for the keys paste mode reacts to (other than the trigger).
pub fn is_paste_mode_key(vk: u32) -> bool {
    pastemode::key_for_vk(vk, 0).is_some()
}

/// 1-based line of a byte offset.
fn line_of(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset.min(text.len())].iter().filter(|&&b| b == b'\n').count() + 1
}

fn syntax_problem(text: &str, e: &toml_edit::TomlError) -> Problem {
    let message = e.message().lines().next().unwrap_or("invalid TOML").trim_end().to_string();
    Problem { line: e.span().map(|s| line_of(text, s.start)), message: format!("not valid TOML ({message})") }
}

/// Reads `text` over `base`.
pub fn parse(text: &str, base: &Settings) -> Loaded {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut out = Loaded { settings: base.clone(), errors: Vec::new(), warnings: Vec::new(), parsed: false };
    let doc = match Document::parse(text) {
        Ok(d) => d,
        Err(e) => {
            out.errors.push(syntax_problem(text, &e));
            return out;
        }
    };
    out.parsed = true;
    let at = |span: Option<std::ops::Range<usize>>| span.map(|s| line_of(text, s.start));
    let mut lines: Vec<(&str, Option<usize>)> = Vec::new();
    let root = doc.as_table();
    for (name, item) in root.iter() {
        let line = at(root.key(name).and_then(|k| k.span()).or_else(|| item.span()));
        if !SECTIONS.contains(&name) {
            out.warnings.push(Problem { line, message: format!("unknown section [{name}] is ignored") });
            continue;
        }
        let Some(table) = item.as_table_like() else {
            out.errors.push(Problem { line, message: format!("{name} must be a section, [{name}]") });
            continue;
        };
        for (key, value) in table.iter() {
            let line = at(table.key(key).and_then(|k| k.span()).or_else(|| value.span()));
            let Some(field) = FIELDS.iter().find(|f| f.section == name && f.key == key) else {
                out.warnings.push(Problem { line, message: format!("unknown setting {key:?} in [{name}] is ignored") });
                continue;
            };
            let line = at(value.span()).or(line);
            lines.push((field.key, line));
            if let Err(e) = (field.read)(&mut out.settings, value) {
                out.errors.push(Problem { line, message: format!("{key} {e}") });
            }
        }
    }
    // A hotkey that clashes gets the base value back, or none if that
    // clashes too. Each hotkey changes at most twice, so this ends.
    for _ in 0..2 * (hotkeys(base).len() + 1) {
        let Some((name, e)) = hotkey_clash(&out.settings) else { break };
        let line = lines.iter().find(|(k, _)| *k == name).and_then(|&(_, l)| l);
        out.errors.push(Problem { line, message: format!("{name} {e}") });
        clear_hotkey(&mut out.settings, name, base);
        if hotkey_clash(&out.settings).is_some_and(|(n, _)| n == name) {
            clear_hotkey(&mut out.settings, name, &Settings::none_keys());
        }
    }
    out.errors.sort_by_key(|p| p.line);
    out.warnings.sort_by_key(|p| p.line);
    out
}

/// `text` (the current file, or "" for none) with `s` written into it. Keys
/// whose value is already right are left exactly as they are, and a missing
/// key is added only if its value isn't the default.
pub fn save(text: &str, s: &Settings) -> Result<String, Problem> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let source = if text.trim().is_empty() { DEFAULT_FILE } else { text };
    let mut doc: DocumentMut = source.parse().map_err(|e| syntax_problem(source, &e))?;
    let defaults = Settings::default();
    for f in FIELDS {
        let value = (f.write)(s);
        let current = doc.get(f.section).and_then(Item::as_table_like).and_then(|t| t.get(f.key));
        match current {
            Some(item) => {
                let mut probe = s.clone();
                if (f.read)(&mut probe, item).is_ok() && probe == *s {
                    continue;
                }
            }
            None if value.to_string() == (f.write)(&defaults).to_string() => continue,
            None => {}
        }
        let root = doc.as_table_mut();
        if !root.get(f.section).is_some_and(Item::is_table_like) {
            root.insert(f.section, Item::Table(Table::new()));
        }
        let table = root.get_mut(f.section).and_then(Item::as_table_like_mut).expect("just made a table");
        match table.get_mut(f.key) {
            // In place, so the key keeps the comment lines above it, and the
            // value keeps its spacing and the comment after it.
            Some(old) => {
                let mut value = value;
                if let Some(v) = old.as_value() {
                    *value.decor_mut() = v.decor().clone();
                }
                *old = Item::Value(value);
            }
            None => {
                table.insert(f.key, Item::Value(value));
            }
        }
    }
    Ok(doc.to_string())
}

/// The file's text; Ok(None) if there is no file.
pub fn read_file(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| "the file is not UTF-8 text".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Writes `s` into the file at `path`, keeping its comments. Writes a temporary
/// file and renames it over the old one, so a failed write leaves the old file.
pub fn write_file(path: &Path, s: &Settings) -> Result<(), String> {
    let old = read_file(path)?.unwrap_or_default();
    let new = save(&old, s).map_err(|p| format!("the settings file has an error ({p}); fix it first"))?;
    if new == old {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, new).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// When the file was last changed, and its size; None if it doesn't exist.
pub type Stamp = Option<(SystemTime, u64)>;

pub fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Loaded {
        parse(text, &Settings::default())
    }

    #[test]
    fn default_file_is_the_defaults() {
        let l = load(DEFAULT_FILE);
        assert_eq!(l.errors, []);
        assert_eq!(l.warnings, []);
        assert_eq!(l.settings, Settings::default());
        // Every key is in it.
        for f in FIELDS {
            assert!(DEFAULT_FILE.contains(&format!("\n{} = ", f.key)), "{}", f.key);
        }
    }

    #[test]
    fn quick_paste_settings() {
        let l = load("[hotkeys]\nquick_paste = \"ctrl+alt+shift\"\nquick_paste_channel = \"Active\"\n");
        assert_eq!(l.errors, []);
        assert_eq!(l.settings.quick_paste, Some(Modifiers(hotkey::MOD_CONTROL | hotkey::MOD_ALT | hotkey::MOD_SHIFT)));
        assert_eq!(l.settings.quick_paste_channel, None);
        let err = |t: &str| load(t).errors.into_iter().map(|p| p.to_string()).collect::<Vec<_>>();
        assert!(err("[hotkeys]\nquick_paste = \"Ctrl+Alt\"")[0].contains("AltGr"));
        assert!(err("[hotkeys]\nquick_paste = \"Win+Shift\"")[0].contains("taskbar"));
        assert_eq!(
            err("[hotkeys]\nquick_paste_channel = 1000"),
            ["line 2: quick_paste_channel must be \"active\" or a channel number from 0 to 999"]
        );
        assert_eq!(err("[hotkeys]\nquick_paste_channel = \"one\"").len(), 1);
        // A hotkey that is one of quick paste's keys: quick paste gives way.
        let l = load("[hotkeys]\nhistory = \"Alt+Shift+3\"\nquick_paste = \"Alt+Shift\"\n");
        assert_eq!(
            l.errors.iter().map(|p| p.to_string()).collect::<Vec<_>>(),
            ["line 3: quick_paste can't be Alt+Shift: Alt+Shift+3 is history's key"]
        );
        assert_eq!(l.settings.quick_paste, None);
        assert!(l.settings.history_key.is_some());
        // Other modifiers, or a key that isn't 1 to 9, don't clash.
        let l =
            load("[hotkeys]\nhistory = \"Alt+Shift+0\"\npitswap = \"Ctrl+Alt+Shift+1\"\nquick_paste = \"Alt+Shift\"\n");
        assert_eq!(l.errors, []);
        // Saving writes both, and only when they changed.
        let s = Settings {
            quick_paste: Modifiers::parse("Alt+Shift").unwrap(),
            quick_paste_channel: Some(3),
            ..Settings::default()
        };
        let text = save(DEFAULT_FILE, &s).unwrap();
        assert!(text.contains("quick_paste = \"Alt+Shift\""));
        assert!(text.contains("quick_paste_channel = 3"));
        assert_eq!(load(&text).settings, s);
        let back = save(&text, &Settings::default()).unwrap();
        assert!(back.contains("quick_paste_channel = \"active\""));
    }

    #[test]
    fn missing_keys_keep_their_defaults() {
        let l = load("");
        assert_eq!((l.settings, l.errors.len(), l.warnings.len()), (Settings::default(), 0, 0));
        let l = load("[capture]\nmax_clips = 20\n");
        assert_eq!(l.settings, Settings { max_clips: 20, ..Settings::default() });
    }

    #[test]
    fn reads_every_key() {
        let text = r#"
[capture]
max_clips = 50
max_age_days = 14
keep_session = false
skip_private = false
store_duplicates = true
copy_toast = false
copy_beep = true
ignore_apps = ["KeePass.exe", " a.EXE "]
ignore_classes = ["Notepad", "Chrome_WidgetWin_1"]
win_shortcuts = true
never_record = ["^secret", "(?i)password:"]
skip_card_numbers = true
sensitive_apps = ["KeePassXC.exe"]
sensitive_titles = [" Bitwarden ", "1Password"]
sensitive_browser_popups = true
sensitive_minutes = 2
[paste_mode]
trigger = "ctrl+b"
preserve_position = false
preview_delay_ms = 250
preview_anchor = "Fixed"
preview_x = -1900
preview_y = 40
default_format = "Sentence_Case"
revert_format = true
cycle_formats = ["uppercase", "common"]
[hotkeys]
action_mode = "Alt+F2"
pitswap = "ctrl+alt+p"
one_time_stop = "Win+Shift+O"
history = "Ctrl+Alt+H"
organizer = "Ctrl+Alt+O"
hold_clip = "Ctrl+Alt+B"
copy_file_path = "Ctrl+Shift+C"
copy_folder_path = "Ctrl+Shift+X"
copy_file_data = "Ctrl+Shift+F"
disable = "Ctrl+Alt+D"
incognito = "Ctrl+Alt+I"
quick_paste = "Alt+Shift"
quick_paste_channel = 2
[history]
keep_days = 7
store_images = true
close_after_paste = false
[edit]
text_editor = " C:\\Tools\\Notepad++\\notepad++.exe "
image_editor = "paint.net"
[startup]
run_at_login = true
[appearance]
theme = "Dark"
preview_theme = " Light "
preview_font_size = 14
preview_lines = 4
preview_footer = false
"#;
        let l = load(text);
        assert_eq!(l.errors, []);
        let s = l.settings;
        assert_eq!(
            s,
            Settings {
                max_clips: 50,
                max_age_days: 14,
                keep_session: false,
                skip_private: false,
                store_duplicates: true,
                copy_toast: false,
                copy_beep: true,
                ignore_apps: vec!["KeePass.exe".into(), "a.EXE".into()],
                ignore_classes: vec!["Notepad".into(), "Chrome_WidgetWin_1".into()],
                win_shortcuts: true,
                never_record: vec!["^secret".into(), "(?i)password:".into()],
                skip_card_numbers: true,
                sensitive_apps: vec!["KeePassXC.exe".into()],
                sensitive_titles: vec!["Bitwarden".into(), "1Password".into()],
                sensitive_browser_popups: true,
                sensitive_minutes: 2,
                trigger: Trigger { vk: 0x42 },
                preserve_position: false,
                preview_delay_ms: 250,
                preview_anchor: Anchor::Fixed,
                preview_x: -1900,
                preview_y: 40,
                default_format: Some(Format::SentenceCase),
                revert_format: true,
                cycle_formats: vec![Format::Uppercase, Format::Common],
                action_mode_key: Some(Hotkey { mods: hotkey::MOD_ALT, vk: 0x71 }),
                pitswap_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_ALT, vk: 0x50 }),
                one_time_stop_key: Some(Hotkey { mods: hotkey::MOD_WIN | hotkey::MOD_SHIFT, vk: 0x4F }),
                history_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_ALT, vk: 0x48 }),
                organizer_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_ALT, vk: 0x4F }),
                hold_clip_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_ALT, vk: 0x42 }),
                copy_file_path_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_SHIFT, vk: 0x43 }),
                copy_folder_path_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_SHIFT, vk: 0x58 }),
                copy_file_data_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_SHIFT, vk: 0x46 }),
                disable_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_ALT, vk: 0x44 }),
                incognito_key: Some(Hotkey { mods: hotkey::MOD_CONTROL | hotkey::MOD_ALT, vk: 0x49 }),
                quick_paste: Some(Modifiers(hotkey::MOD_ALT | hotkey::MOD_SHIFT)),
                quick_paste_channel: Some(2),
                keep_days: 7,
                store_images: true,
                close_after_paste: false,
                text_editor: "C:\\Tools\\Notepad++\\notepad++.exe".into(),
                image_editor: "paint.net".into(),
                run_at_login: true,
                theme: Theme::Dark,
                preview_theme: Some(Theme::Light),
                preview_font_size: 14,
                preview_lines: 4,
                preview_footer: false,
            }
        );
        // An empty cycle and no default are allowed.
        let l = load("[paste_mode]\ncycle_formats = []\ndefault_format = \"NONE\"\n");
        assert_eq!((l.errors.len(), l.settings.cycle_formats.len(), l.settings.default_format), (0, 0, None));
    }

    #[test]
    fn wrong_values_are_errors_with_lines_and_keep_the_base() {
        let text = "[capture]\nmax_clips = \"ten\"\ncopy_toast = false\n\n[paste_mode]\ntrigger = \"Ctrl+X\"\n";
        let l = load(text);
        let msgs: Vec<String> = l.errors.iter().map(|p| p.to_string()).collect();
        assert_eq!(
            msgs,
            [
                "line 2: max_clips must be a whole number from 0 to 1000000",
                "line 6: trigger can't be Ctrl+X: X is a paste-mode key",
            ]
        );
        // The valid key still applies; the wrong ones keep the base.
        assert!(!l.settings.copy_toast);
        assert_eq!(l.settings.max_clips, 0);
        assert_eq!(l.settings.trigger, Trigger::DEFAULT);
    }

    #[test]
    fn value_checks() {
        let err = |t: &str| load(t).errors.first().map(|p| p.message.clone()).unwrap_or_default();
        assert!(err("[capture]\nmax_clips = -1").contains("from 0 to"));
        assert!(err("[capture]\nmax_clips = 1000001").contains("from 0 to"));
        assert!(err("[capture]\ncopy_beep = 1").contains("true or false"));
        assert!(err("[capture]\nignore_apps = \"KeePass.exe\"").contains("list"));
        assert!(err("[capture]\nignore_apps = [\"KeePass\"]").contains("exe file names"));
        assert!(err("[capture]\nignore_apps = [\"C:\\\\x\\\\a.exe\"]").contains("without a folder"));
        assert!(err("[paste_mode]\ntrigger = \"Shift+V\"").contains("must be Ctrl and one key"));
        assert!(err("[paste_mode]\ntrigger = \"Ctrl+5\"").contains("paste-mode key"));
        assert!(err("[paste_mode]\ntrigger = \"Ctrl+C\"").contains("paste-mode key"));
        // The paste-mode keys added in M5, and J in M13.
        for k in ["Z", "Q", "S", "E", "T", "F1", "F", "H", "J"] {
            assert!(err(&format!("[paste_mode]\ntrigger = \"Ctrl+{k}\"")).contains("paste-mode key"), "{k}");
        }
        assert!(err("[paste_mode]\npreview_anchor = \"top\"").contains("\"mouse\""));
        assert!(err("[appearance]\npreview_theme = \"blue\"").contains("\"same\""));
        let l = load("[appearance]\ntheme = \"light\"\npreview_theme = \"SAME\"\n");
        assert_eq!((l.errors.len(), l.settings.preview_theme), (0, None));
        assert!(err("[capture]\nignore_classes = [\"\"]").contains("window class names"));
        assert!(err("[capture]\nignore_classes = \"Notepad\"").contains("list"));
        assert!(err("[capture]\nsensitive_titles = [\" \"]").contains("window titles"));
        assert!(err("[capture]\nsensitive_titles = \"Bitwarden\"").contains("list"));
        assert!(err("[edit]\ntext_editor = \"\"").contains("program name"));
        assert!(err("[edit]\nimage_editor = \"\\\"a b\\\" c\"").contains("without quotes"));
        assert!(err("[history]\nkeep_days = -1").contains("0 to 36500"));
        assert!(err("[capture]\nmax_age_days = 36501").contains("0 to 36500"));
        assert!(err("[capture]\nsensitive_minutes = 0").contains("1 to 1440"));
        assert!(err("[capture]\nsensitive_apps = [\"KeePass\"]").contains("exe file names"));
        assert!(err("[capture]\nnever_record = \"x\"").contains("list of patterns"));
        assert!(
            err("[capture]\nnever_record = [\"ok\", \"(\"]").contains("pattern 2: is not a valid regular expression")
        );
        assert!(err("[capture]\nnever_record = [\"\"]").contains("pattern 1: is empty"));
        assert!(err("[capture]\nkeep_session = 0").contains("true or false"));
        assert!(err("[history]\nstore_images = \"yes\"").contains("true or false"));
        assert!(err("[paste_mode]\npreview_delay_ms = 6000").contains("0 to 5000"));
        assert!(err("[paste_mode]\ndefault_format = \"bold\"").contains("unknown format \"bold\""));
        assert!(err("[paste_mode]\ndefault_format = \"regex_replace\"").contains("only in Common Formats"));
        assert!(err("[paste_mode]\ncycle_formats = \"common\"").contains("list of format names"));
        assert!(err("[paste_mode]\ncycle_formats = [\"none\"]").contains("always first"));
        assert!(err("[paste_mode]\ncycle_formats = [\"common\", \"Common\"]").contains("twice"));
        assert!(err("[paste_mode]\ncycle_formats = [\"regex_replace\"]").contains("only in Common Formats"));
        assert!(err("capture = 5").contains("must be a section"));
        // Inline tables are tables too.
        assert_eq!(load("capture = { max_clips = 3 }").settings.max_clips, 3);
        assert_eq!(load("[paste_mode]\ntrigger = \"Ctrl+0\"").settings.trigger.vk, 0x30);
    }

    #[test]
    fn hotkey_checks_and_clashes() {
        let l = load("[hotkeys]\naction_mode = \"\"\npitswap = \"Ctrl+Alt+P\"\n");
        assert_eq!(l.errors, []);
        assert_eq!(
            (l.settings.action_mode_key, l.settings.pitswap_key.map(|h| h.to_string())),
            (None, Some("Ctrl+Alt+P".into()))
        );
        let err = |t: &str| load(t).errors.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        assert_eq!(
            err("[hotkeys]\npitswap = \"Shift+P\""),
            ["line 2: pitswap must have Ctrl, Alt or Win in it, such as \"Ctrl+Shift+A\""]
        );
        assert_eq!(
            err("[hotkeys]\none_time_stop = \"Ctrl+C\""),
            ["line 2: one_time_stop can't be Ctrl+C: that is how programs copy and cut"]
        );
        assert_eq!(err("[hotkeys]\npitswap = 5"), ["line 2: pitswap must be text in quotes"]);
        // The same key twice: the later one is wrong, and gets its default (none).
        let l = load("[hotkeys]\npitswap = \"Ctrl+Shift+A\"\n");
        assert_eq!(
            l.errors.iter().map(|p| p.to_string()).collect::<Vec<_>>(),
            ["line 2: pitswap can't be Ctrl+Shift+A: action_mode has it already"]
        );
        assert_eq!(l.settings.pitswap_key, None);
        assert!(l.settings.action_mode_key.is_some());
        // The trigger with Ctrl alone opens paste mode.
        let l = load("[paste_mode]\ntrigger = \"Ctrl+B\"\n[hotkeys]\naction_mode = \"Ctrl+B\"\n");
        assert_eq!(
            l.errors.iter().map(|p| p.to_string()).collect::<Vec<_>>(),
            ["line 4: action_mode can't be Ctrl+B: that opens paste mode (trigger)"]
        );
        assert_eq!(l.settings.action_mode_key, Settings::default().action_mode_key);
        // With win_shortcuts, Win+C and Win+X copy and cut.
        let l =
            load("[capture]\nwin_shortcuts = true\n[hotkeys]\norganizer = \"Win+C\"\nhold_clip = \"Win+Shift+X\"\n");
        assert_eq!(
            l.errors.iter().map(|p| p.to_string()).collect::<Vec<_>>(),
            ["line 4: organizer can't be Win+C: with win_shortcuts it copies or cuts"]
        );
        assert_eq!((l.settings.organizer_key, l.settings.hold_clip_key.is_some()), (None, true));
        assert!(load("[hotkeys]\norganizer = \"Win+C\"\n").errors.is_empty());
        // A clash with the default as well leaves no key.
        let l = load(
            "[paste_mode]\ntrigger = \"Ctrl+B\"\n[hotkeys]\naction_mode = \"Ctrl+B\"\npitswap = \"Ctrl+Shift+A\"\n",
        );
        assert_eq!(l.errors.len(), 2, "{:?}", l.errors);
        assert_eq!(
            (l.settings.action_mode_key.map(|h| h.to_string()), l.settings.pitswap_key),
            (Some("Ctrl+Shift+A".into()), None)
        );
        assert_eq!(hotkey_clash(&l.settings), None);
        // Saving writes "" for none, and reads back.
        let s = Settings { action_mode_key: None, ..Settings::default() };
        let out = save(DEFAULT_FILE, &s).unwrap();
        assert!(out.contains("\naction_mode = \"\"\n"), "{out}");
        assert_eq!(load(&out).settings, s);
    }

    #[test]
    fn syntax_errors_name_the_line() {
        let l = load("[capture]\nmax_clips = 5\ncopy_toast = tru\n");
        assert_eq!(l.errors.len(), 1);
        assert_eq!(l.errors[0].line, Some(3), "{}", l.errors[0]);
        assert!(l.errors[0].message.starts_with("not valid TOML"), "{}", l.errors[0]);
        // Nothing from a file that doesn't parse is applied.
        assert_eq!(l.settings.max_clips, 0);
        assert!(!l.parsed);
        assert!(load("").parsed);
        let l = load("[capture\n");
        assert_eq!(l.errors[0].line, Some(1), "{}", l.errors[0]);
    }

    #[test]
    fn unknown_keys_and_sections_are_warnings() {
        let l = load("[capture]\nmax_clip = 5\n\n[colours]\nx = 1\n");
        assert_eq!(l.errors, []);
        let msgs: Vec<String> = l.warnings.iter().map(|p| p.to_string()).collect();
        assert_eq!(
            msgs,
            [
                "line 2: unknown setting \"max_clip\" in [capture] is ignored",
                "line 4: unknown section [colours] is ignored"
            ]
        );
    }

    #[test]
    fn bom_is_skipped() {
        assert_eq!(load("\u{FEFF}[capture]\nmax_clips = 7\n").settings.max_clips, 7);
    }

    #[test]
    fn save_keeps_comments_order_and_untouched_values() {
        let text = "# mine\n[paste_mode]\n# the key\ntrigger = \"ctrl+v\"   # lower case on purpose\n\n[capture]\nmax_clips = 0 # none\ncopy_toast = true\n";
        // Nothing changed: the file is left byte for byte.
        let s = load(text).settings;
        assert_eq!(save(text, &s).unwrap(), text);

        let s = Settings { trigger: Trigger { vk: 0x42 }, max_clips: 25, ..s };
        let out = save(text, &s).unwrap();
        assert!(
            out.starts_with("# mine\n[paste_mode]\n# the key\ntrigger = \"Ctrl+B\"   # lower case on purpose\n"),
            "{out}"
        );
        assert_eq!(out.lines().count(), text.lines().count(), "no other key added:\n{out}");
        assert!(out.contains("max_clips = 25 # none\ncopy_toast = true\n"), "{out}");
        // It reads back as `s`.
        let back = load(&out);
        assert_eq!((back.errors.len(), back.warnings.len()), (0, 0), "{out}");
        assert_eq!(back.settings, s);
    }

    #[test]
    fn save_fixes_wrong_values_and_missing_sections() {
        let text = "[capture]\nmax_clips = \"lots\"  # oops\n";
        let s = Settings::default();
        let out = save(text, &s).unwrap();
        assert_eq!(out, "[capture]\nmax_clips = 0  # oops\n");
        assert_eq!(load(&out).settings, s);
        // A missing section is added for a value that isn't the default.
        let out = save(text, &Settings { run_at_login: true, ..s.clone() }).unwrap();
        assert!(out.ends_with("\n[startup]\nrun_at_login = true\n"), "{out}");
        // A non-table section is replaced.
        let out = save("startup = 1\n", &Settings { run_at_login: true, ..s.clone() }).unwrap();
        assert!(load(&out).settings.run_at_login, "{out}");
    }

    #[test]
    fn save_into_nothing_writes_the_commented_default() {
        let s = Settings { run_at_login: true, ..Settings::default() };
        let out = save("", &s).unwrap();
        assert!(out.starts_with("# Clipjump Rust settings."));
        assert!(out.contains("# Start Clipjump Rust when you log on to Windows.\nrun_at_login = true\n"), "{out}");
        assert_eq!(save("  \n", &Settings::default()).unwrap(), DEFAULT_FILE);
    }

    #[test]
    fn save_refuses_a_file_that_does_not_parse() {
        let e = save("[capture\n", &Settings::default()).unwrap_err();
        assert_eq!(e.line, Some(1));
    }

    #[test]
    fn file_round_trip() {
        let dir = std::env::temp_dir().join(format!("clipjump-rs-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("clipjump-rs.toml");
        assert_eq!(read_file(&path), Ok(None));
        assert_eq!(stamp(&path), None);
        let s = Settings { max_clips: 9, ..Settings::default() };
        write_file(&path, &s).unwrap();
        let text = read_file(&path).unwrap().unwrap();
        assert_eq!(load(&text).settings, s);
        assert!(stamp(&path).is_some());
        assert!(!dir.join("clipjump-rs.toml.tmp").exists());
        std::fs::write(&path, [0xFF, 0xFE, 0x00]).unwrap();
        assert!(read_file(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
