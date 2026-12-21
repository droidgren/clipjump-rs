//! English UI strings, kept in one place.

pub const APP_NAME: &str = "Clipjump Rust";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const TRAY_TIP: &str = "Clipjump Rust";

/// "1 clip", "3 clips".
pub fn clip_count(n: usize) -> String {
    if n == 1 { "1 clip".into() } else { format!("{n} clips") }
}

pub fn channel_count(n: usize) -> String {
    if n == 1 { "1 channel".into() } else { format!("{n} channels") }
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

/// The header over a join (J): "{Default} Clips 1 to 3 of 12, joined".
pub fn pm_header_joined(channel: &str, from: usize, to: usize, n: usize) -> String {
    format!("{{{channel}}} Clips {from} to {to} of {n}, joined")
}

pub const PM_JOINED: &str =
    "Joined oldest first, one per line. Releasing Ctrl pastes them and keeps them as a new clip.";
pub const PM_JOIN_TEXT_ONLY: &str = "Only text clips can be joined.";
pub const PM_JOIN_NO_OLDER: &str = "There is no older clip to join.";

/// The header over the unrecorded clipboard: "{Default} Clipboard".
pub fn pm_header_live(channel: &str) -> String {
    format!("{{{channel}}} Clipboard")
}

pub const PM_EMPTY: &str = "No clips yet. Copy something first.\nRelease Ctrl to close.";
/// Under `PM_EMPTY` when there is more than one channel.
pub const PM_EMPTY_CHANNELS: &str = "Up and Down switch to other channels.";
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
pub const PM_DELETE_NEXT: &str = "Press X again to move it to another channel instead.";
pub const PM_MOVE_TITLE: &str = "Move";
pub const PM_MOVE_HINT: &str = "Release Ctrl to choose the channel to move this clip to.";
pub const PM_MOVE_NEXT: &str = "Press X again to copy it instead.";
pub const PM_COPY_TITLE: &str = "Copy";
pub const PM_COPY_HINT: &str = "Release Ctrl to choose the channel to copy this clip to.";
pub const PM_COPY_NEXT: &str = "Press X again to delete all clips in this channel instead.";
pub const PM_DELETE_ALL_TITLE: &str = "Delete all";
pub const PM_DELETE_ALL_NEXT: &str = "Press X again to cancel instead.";

/// Delete all, in paste mode: "Release Ctrl to delete all 5 clips in {Default}."
pub fn pm_delete_all_hint(channel: &str, n: usize) -> String {
    format!("Release Ctrl to delete all {} in {{{channel}}}. You are asked first.", clip_count(n))
}

pub const TOAST_CANCELLED: &str = "Cancelled";
pub const TOAST_DELETED: &str = "Clip deleted";

pub fn paste_failed_toast(err: &str) -> String {
    format!("{APP_NAME} could not paste:\n{err}")
}

/// The line under the paste-mode header, if any: "Fixed · Tags: a b ·
/// Format: Sentence case", or "Deleted in 4 min" first for a copy from a
/// sensitive program.
pub fn pm_details(fixed: bool, tags: &str, format: Option<&str>, expires_min: Option<i64>) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(m) = expires_min {
        parts.push(format!("Deleted in {} min", m.max(1)));
    }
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
Up / Down: next / previous channel\n\
X: cancel, delete, move, copy, delete all\n\
Z: change the paste format\n\
Space: fix the clip at its position\n\
Q: move the clip to the top\n\
S: put the clip on the clipboard\n\
E: export the clip to a file\n\
T: tag the clip\n\
H: edit the clip in a text or image editor\n\
Enter: paste now and stay in paste mode\n\
F: search all channels\n\
J: join the next older clip to this one\n\
Shift as you release Ctrl: paste, then delete\n\
F1: hide this list";

/// Quick paste found no such clip.
pub fn quick_paste_missing_toast(channel: &str, k: u32) -> String {
    format!("{{{channel}}} has no clip {k}")
}

pub fn quick_paste_no_channel_toast(id: u32) -> String {
    format!("Quick paste: there is no channel {id}")
}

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

/// Most characters of clip text a preview shows.
pub const PREVIEW_CHARS: usize = 250;

/// The preview's footer (`preview_footer`): where and when a clip was copied.
pub fn pm_footer(source: Option<&str>, age_ms: i64) -> String {
    match source.filter(|s| !s.is_empty()) {
        Some(s) => format!("Copied in {s}, {}", ago(age_ms)),
        None => format!("Copied {}", ago(age_ms)),
    }
}

/// How long ago, roughly: "just now", "5 minutes ago", "3 hours ago",
/// "2 days ago", "4 months ago", "2 years ago". A time in the future (the
/// clock was set back) is "just now".
pub fn ago(ms: i64) -> String {
    let min = ms / 60_000;
    let (n, unit) = match min {
        ..1 => return "just now".into(),
        1..60 => (min, "minute"),
        60..1440 => (min / 60, "hour"),
        1440..43_200 => (min / 1440, "day"),
        43_200..525_600 => (min / 43_200, "month"),
        _ => (min / 525_600, "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// The clip text as the preview shows it: at most `lines` lines (the
/// `preview_lines` setting) and `PREVIEW_CHARS` characters, with "…" if cut
/// short. `more`: the stored preview is already a cut of a longer text.
pub fn preview_body(preview: &str, more: bool, lines: usize) -> String {
    if preview.trim().is_empty() {
        return PM_BLANK.to_string();
    }
    let mut out = String::new();
    let mut cut = more;
    for (i, line) in preview.split('\n').enumerate() {
        if i == lines.max(1) {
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

// Channels.

/// The toast after a channel switch outside paste mode: "Channel 2 {pit} is active".
pub fn channel_active_toast(id: u32, name: &str) -> String {
    format!("Channel {id} {{{name}}} is active")
}

/// Action Mode, a digit past the last channel.
pub fn channel_missing_toast(n: u32, next: u32) -> String {
    format!("There is no channel {n}. {next} makes a new one.")
}

/// After Move or Copy: "Clip moved to {pit}".
pub fn moved_toast(channel: &str, copy: bool) -> String {
    format!("Clip {} to {{{channel}}}", if copy { "copied" } else { "moved" })
}

pub fn all_deleted_toast(channel: &str, n: usize) -> String {
    format!("All {} in {{{channel}}} deleted", clip_count(n))
}

/// The Delete all prompt.
pub fn delete_all_prompt(channel: &str, n: usize) -> String {
    format!("Delete all {} in {{{channel}}}?", clip_count(n))
}
pub const DELETE_ALL_DETAIL: &str = "Fixed clips are deleted too. This can't be undone.";
pub const DELETE_ALL_KEYS: &str = "Y: delete them \u{00B7} N or Esc: keep them";

/// The prompt before a copy goes into a protected channel.
pub fn protected_prompt(channel: &str) -> String {
    format!("{{{channel}}} is a protected channel")
}
pub const PROTECTED_DETAIL: &str = "Record this copy in it?";
/// `default`: the name of channel 0, where Insert records it instead.
pub fn protected_keys(default: &str) -> String {
    format!("Y: yes \u{00B7} N or Esc: no \u{00B7} Insert: record it in {{{default}}} instead")
}
pub const TOAST_NOT_RECORDED: &str = "Not recorded";

pub const PITSWAP_NO_PIT: &str = "There is no channel named pit.\nRename one to pit first (Action Mode, R).";
pub fn pitswap_on_toast(pit: &str) -> String {
    format!("PitSwap: now in {{{pit}}}")
}
pub fn pitswap_off_toast(back: &str) -> String {
    format!("PitSwap off: back in {{{back}}}")
}
pub fn pitswap_here_toast(pit: &str) -> String {
    format!("{{{pit}}} is already the active channel.")
}

pub const TOAST_ONCE_ON: &str = "One-time stop: the next copy isn't recorded.";
pub const TOAST_ONCE_OFF: &str = "One-time stop cancelled.";
pub const TOAST_ONCE_USED: &str = "One-time stop: that copy wasn't recorded.";

/// The tray tooltip during a one-time stop.
pub fn tray_tip_once(channel: &str, n: usize) -> String {
    format!("{} (one-time stop)", tray_tip(channel, n))
}

/// The Move / Copy window.
pub const CHOOSE_MOVE_TITLE: &str = "Move to a channel - Clipjump Rust";
pub const CHOOSE_COPY_TITLE: &str = "Copy to a channel - Clipjump Rust";
/// "{Default} Clip 3: move it to".
pub fn choose_prompt(header: &str, copy: bool) -> String {
    format!("{header}: {} it to", if copy { "copy" } else { "move" })
}
/// A channel in the list: "1 - pit".
pub fn channel_label(id: u32, name: &str) -> String {
    format!("{id} - {name}")
}
pub fn new_channel_label(id: u32) -> String {
    format!("{id} - (a new channel)")
}

/// The Rename window.
pub const RENAME_TITLE: &str = "Rename channel - Clipjump Rust";
pub fn rename_prompt(id: u32, name: &str) -> String {
    format!("Channel {id} {{{name}}}: new name (start it with _ to protect it):")
}
pub fn renamed_toast(id: u32, name: &str) -> String {
    format!("Channel {id} is now {{{name}}}")
}
pub const TAGS_TITLE: &str = "Tags - Clipjump Rust";

// Action Mode.

pub const ACTION_TITLE: &str = "Action Mode";
/// The keys, one per line: a tab between key and action.
pub fn action_menu(enabled: bool, once: bool, incognito: bool) -> String {
    format!(
        "0\u{2013}9\tSwitch to that channel; one past the last makes a new one\n\
         P\tPitSwap: to the pit channel and back\n\
         T\tOne-time stop{}\n\
         D\t{} Clipjump Rust\n\
         I\tIncognito {}\n\
         R\tRename this channel\n\
         E\tSettings\n\
         H\tHistory\n\
         O\tChannel Organizer\n\
         B\tHold: copy without recording\n\
         C\tCopy the paths of the selected files\n\
         X\tCopy the path of the open folder\n\
         F\tCopy the contents of the selected file\n\
         L\tIgnore list\n\
         F2\tPaste-mode keys\n\
         Esc\tClose",
        if once { " (on: T cancels it)" } else { ": don't record the next copy" },
        if enabled { "Disable" } else { "Enable" },
        if incognito { "off (it is on)" } else { "on: copies stay out of the history" }
    )
}
/// The channel line: "Channels: 0 Default · [1 pit] · 2 _secret", the active one in brackets.
pub fn action_channels<'a>(names: impl IntoIterator<Item = &'a str>, active: u32) -> String {
    let list: Vec<String> = names
        .into_iter()
        .enumerate()
        .map(|(i, n)| if i as u32 == active { format!("[{i} {n}]") } else { format!("{i} {n}") })
        .collect();
    format!("Channels: {}", list.join(" \u{00B7} "))
}
pub const ACTION_PM_KEYS_BACK: &str = "F2: back to Action Mode \u{00B7} Esc: close";

/// A hotkey that another program has.
pub fn hotkey_failed_toast(hotkey: &str, what: &str) -> String {
    format!("{hotkey} ({what}) is in use by another program.\nChoose another key in the settings.")
}
pub const HOTKEY_ACTION_MODE: &str = "Action Mode";
pub const HOTKEY_PITSWAP: &str = "PitSwap";
pub const HOTKEY_ONE_TIME_STOP: &str = "one-time stop";
pub const HOTKEY_HISTORY: &str = "History";
pub const HOTKEY_ORGANIZER: &str = "Channel Organizer";
pub const HOTKEY_HOLD_CLIP: &str = "hold";
pub const HOTKEY_COPY_FILE_PATH: &str = "copy file paths";
pub const HOTKEY_COPY_FOLDER_PATH: &str = "copy folder path";
pub const HOTKEY_COPY_FILE_DATA: &str = "copy file contents";
pub const HOTKEY_DISABLE: &str = "disable";
pub const HOTKEY_INCOGNITO: &str = "incognito";
pub const HOTKEY_QUICK_PASTE: &str = "quick paste";

/// A tray menu item with the hotkey that does the same: "&Disable\tCtrl+Alt+D".
pub fn menu_with_key(item: &str, key: Option<&str>) -> String {
    match key {
        Some(k) => format!("{item}\t{k}"),
        None => item.to_string(),
    }
}

pub const MENU_ACTION_MODE: &str = "Action &Mode";
pub const MENU_ABOUT: &str = "&About Clipjump Rust";
pub const MENU_EXIT: &str = "E&xit";
pub const MENU_SETTINGS: &str = "&Settings...";
pub const MENU_OPEN_DATA_FOLDER: &str = "Open data &folder";
pub const MENU_RUN_AT_STARTUP: &str = "&Run at startup";
pub const MENU_DISABLE: &str = "&Disable";
pub const MENU_HISTORY: &str = "&History...";
pub const MENU_INCOGNITO: &str = "&Incognito";
pub const MENU_ORGANIZER: &str = "Channel &Organizer...";
pub const MENU_CLEAR_HISTORY: &str = "&Clear history...";
pub const MENU_DELETE_ALL_CLIPS: &str = "Delete a&ll clips...";
pub const MENU_MAINTENANCE: &str = "Main&tenance";
pub const MENU_COMPACT: &str = "&Compact database";
pub const MENU_BACKUP: &str = "&Back up...";
pub const MENU_RESTORE: &str = "&Restore...";

// Maintenance (tray menu): the database's upkeep.

pub const BACKUP_TITLE: &str = "Back up the clips - Clipjump Rust";
pub const RESTORE_TITLE: &str = "Restore the clips - Clipjump Rust";
pub const TOAST_COMPACTING: &str = "Compacting the database...";
pub fn compacted_toast(before: u64, after: u64) -> String {
    format!("Database compacted: {} \u{2192} {}", crate::list::human_size(before), crate::list::human_size(after))
}
pub fn compact_failed_toast(e: &str) -> String {
    format!("Cannot compact the database: {e}")
}
/// The file name a backup is offered under, with today's date.
pub fn backup_name(date: &str) -> String {
    format!("clipjump-rs-backup-{date}.db")
}
pub fn backed_up_toast(path: &str, size: u64) -> String {
    format!("Backed up to {path} ({})", crate::list::human_size(size))
}
pub fn backup_failed(e: &str) -> String {
    format!("The backup failed: {e}")
}
pub fn backup_needs(version: &str) -> String {
    format!(
        "Back up and Restore need SQLite 3.27 or later, and this Windows has {version}. Copy the data folder \
         while Clipjump Rust isn't running instead."
    )
}
/// The question before a restore. `info`: what the backup holds.
pub fn confirm_restore(file: &str, info: crate::store::upkeep::BackupInfo) -> String {
    format!(
        "Restore {} in {} and {} from {file}?\n\nThe clips, channels and history you have now are replaced \
         (the settings stay). Clipjump Rust restarts, and keeps the database it had as \
         clipjump-rs.db.before-restore in the data folder.",
        clip_count(info.clips as usize),
        channel_count(info.channels as usize),
        if info.history == 1 { "1 history entry".to_string() } else { format!("{} history entries", info.history) }
    )
}
pub fn restore_refused(file: &str, e: &str) -> String {
    format!("{file} can't be restored: {e}")
}
pub fn restore_failed(e: &str) -> String {
    format!("The restore failed: {e}")
}
pub fn restart_failed(e: &str) -> String {
    format!("Clipjump Rust couldn't restart itself ({e}). Exit it and start it again to finish the restore.")
}
pub const RESTORED_NOTE: &str =
    "Restored from the backup. The database before it is kept as clipjump-rs.db.before-restore.";
pub fn restore_not_finished(e: &str) -> String {
    format!("The backup wasn't restored ({e}); the clips you had are still there.")
}
pub fn database_line(size: u64) -> String {
    format!("Database: {}", crate::list::human_size(size))
}

// Clear history and Delete all clips (tray menu).

pub const CLEAR_TITLE: &str = "Clipjump Rust";
pub fn confirm_clear_history(n: u64) -> String {
    format!("Delete all {} from the history?\n\nThis can't be undone.", entry_count(n as usize))
}
pub const TOAST_HISTORY_EMPTY: &str = "The history is empty.";
pub const TOAST_HISTORY_CLEARED: &str = "The history is cleared.";
/// `fixed` of the `clips` are fixed.
pub fn confirm_delete_all(clips: usize, channels: usize, fixed: usize) -> String {
    let fixed = match fixed {
        0 => String::new(),
        1 => ", the fixed one too".to_string(),
        _ => ", fixed ones too".to_string(),
    };
    let where_ = if channels == 1 { "the channel".to_string() } else { format!("all {channels} channels") };
    format!("Delete all {} in {where_}{fixed}?\n\nThe channels stay. This can't be undone.", clip_count(clips))
}
pub const TOAST_NO_CLIPS: &str = "There are no clips to delete.";
pub fn all_clips_deleted_toast(n: usize) -> String {
    format!("All {} deleted", clip_count(n))
}

/// A copy that `never_record` or the card-number check keeps out (only said
/// when it was asked for: Insert on a held copy).
pub fn not_recorded_toast(why: crate::capture::NeverRecord) -> String {
    match why {
        crate::capture::NeverRecord::Pattern(n) => {
            format!("Not recorded: it matches pattern {n} of the copies never to record.")
        }
        crate::capture::NeverRecord::CardNumber => "Not recorded: it is a payment card number.".into(),
    }
}

/// The tray tooltip while disabled.
pub fn tray_tip_disabled(channel: &str, n: usize) -> String {
    format!("{} (disabled)", tray_tip(channel, n))
}

pub const TOAST_DISABLED: &str = "Clipjump Rust is disabled.\nCopies aren't recorded and Ctrl+V pastes as usual.";
pub const TOAST_ENABLED: &str = "Clipjump Rust is enabled again.";

/// The tray tooltip in incognito mode.
pub fn tray_tip_incognito(tip: &str) -> String {
    format!("{tip} (incognito)")
}
pub const TOAST_INCOGNITO_ON: &str = "Incognito: copies still become clips, but are not kept in the history.";
pub const TOAST_INCOGNITO_OFF: &str = "Incognito off: copies are kept in the history again.";
pub const TOAST_NO_HISTORY: &str = "The history is off: set the days to keep it in the settings.";

// Search-paste mode (F in paste mode).

pub const SEARCH_CUE: &str = "Search all channels";
/// The details line over a match: "Match 2 of 5".
pub fn search_match(k: usize, n: usize) -> String {
    format!("Match {k} of {n}")
}
pub const SEARCH_NO_MATCH: &str = "No match";
pub const SEARCH_NO_MATCH_HINT: &str = "Change the search, or press Esc to cancel.";
pub const SEARCH_KEYS: &str = "Up / Down: older / newer match \u{00B7} Enter: paste \u{00B7} Ctrl+Enter: paste, keep searching \u{00B7} \
Ctrl+F: back to paste mode \u{00B7} Esc: cancel";
pub const SEARCH_START: &str = "Type words to find in the clips and tags of every channel.";

// History.

pub const HISTORY_TITLE: &str = "History - Clipjump Rust";
pub const HIS_COL_CLIP: &str = "Clip";
pub const HIS_COL_DATE: &str = "Copied";
pub const HIS_COL_SIZE: &str = "Size";
pub const HIS_COL_FROM: &str = "From";
pub const HIS_MENU_PREVIEW: &str = "Pre&view\tEnter";
pub const HIS_MENU_PASTE: &str = "&Paste\tSpace";
pub const HIS_MENU_COPY: &str = "&Copy\tCtrl+C";
pub const HIS_MENU_EXPORT: &str = "&Export to a file\tCtrl+E";
pub const HIS_MENU_DELETE: &str = "&Delete\tDel";
pub const HIS_MENU_HOLD: &str = "&Hold\tAlt+C";
pub const HIS_MENU_EDIT: &str = "&Edit\tCtrl+H";
pub const HISTORY_GONE: &str = "This entry is no longer in the history.";
pub const NO_PASTE_TARGET: &str = "there is no window to paste into";

/// "1 entry", "3 entries".
pub fn entry_count(n: usize) -> String {
    if n == 1 { "1 entry".into() } else { format!("{n} entries") }
}

/// A history entry in the list, on one line.
pub fn history_label(kind: crate::model::Kind, preview: &str) -> String {
    use crate::model::Kind;
    let one_line = match kind {
        Kind::Files => {
            let mut lines = preview.lines();
            let head = lines.next().unwrap_or_default();
            let rest: Vec<&str> = lines.collect();
            if rest.is_empty() { head.to_string() } else { format!("{head}: {}", rest.join(", ")) }
        }
        _ => preview.split_whitespace().collect::<Vec<_>>().join(" "),
    };
    if one_line.is_empty() {
        return PM_BLANK.to_string();
    }
    const MAX: usize = 260;
    if one_line.chars().count() > MAX {
        let mut s: String = one_line.chars().take(MAX).collect();
        s.push_str(PM_MORE);
        s
    } else {
        one_line
    }
}

/// The status line under the list, and the keys.
pub fn history_status(shown: usize, total: usize, size: &str) -> String {
    let count = if shown == total {
        format!("{}, {size}", entry_count(total))
    } else {
        format!("{shown} of {}, {size} in all", entry_count(total))
    };
    format!("{count}\nSpace: paste \u{00B7} Enter: preview \u{00B7} Del: delete")
}

pub fn history_clear_prompt(n: usize) -> String {
    format!("Delete all {} in the history? This can't be undone.", entry_count(n))
}

pub fn history_exported(path: &str) -> String {
    format!("Exported to\n{path}")
}

pub fn copy_failed(err: &str) -> String {
    format!("{APP_NAME} could not put it on the clipboard:\n{err}")
}

pub fn history_failed(err: &str) -> String {
    format!("{APP_NAME} could not change the history:\n{err}")
}

pub const PREVIEW_TITLE: &str = "Preview - Clipjump Rust";
pub fn preview_image_title(width: u32, height: u32) -> String {
    format!("{} - {APP_NAME}", image_preview(width, height))
}
/// "Text, 12 lines - Clipjump Rust".
pub fn preview_text_title(kind: crate::model::Kind, lines: usize) -> String {
    let what = if kind == crate::model::Kind::Files { "Files" } else { "Text" };
    let lines = if lines == 1 { "1 line".to_string() } else { format!("{lines} lines") };
    format!("{what}, {lines} - {APP_NAME}")
}
pub fn preview_not_found(what: &str) -> String {
    format!("\"{what}\" is not in the text.")
}

// Editing clips (H in paste mode, Ctrl+H in the Organizer and History).

/// After the editor starts: "{Default} Clip 3 is open in notepad.exe".
pub fn edit_started_toast(what: &str, editor: &str) -> String {
    format!("{what} is open in {editor}.\nEach time you save the file, the clip changes.")
}
pub fn edit_clip_name(channel: &str, k: usize) -> String {
    format!("{{{channel}}} Clip {k}")
}
pub const EDIT_HISTORY_NAME: &str = "The history entry";
pub const EDIT_FILES: &str = "Clips of copied files can't be edited.";
pub const EDIT_HISTORY_TEXT_ONLY: &str = "Only text in the history can be edited.";
pub const EDIT_GONE: &str = "That clip is no longer there.";
pub const EDIT_NOTHING: &str = "This clip holds no text or picture to edit.";
pub const TOAST_EDITED: &str = "Clip changed";
pub fn edit_failed_toast(err: &str) -> String {
    format!("{APP_NAME} could not edit the clip:\n{err}")
}

// Hold (Action Mode B): a copy shown, not recorded.

pub const HOLD_TITLE: &str = "Held, not recorded";
/// `paste`: the paste-mode trigger ("Ctrl+V"); `channel`: the active
/// channel, where Insert records it.
pub fn hold_keys(paste: &str, channel: &str) -> String {
    format!(
        "{paste}: paste it \u{00B7} Insert: record it in {{{channel}}} \u{00B7} F2: Common Formats \u{00B7} Esc: close"
    )
}
pub const HOLD_NOT_TEXT: &str = "Common Formats change text only.";
pub const TOAST_HOLD_NOTHING: &str = "Nothing was copied, so there is nothing to hold.";

// Copying paths and file contents (Action Mode C, X and F).

pub const EXPLORER_ONLY: &str = "This works in File Explorer and on the desktop.";
pub const NOTHING_SELECTED: &str = "Nothing is selected.";
pub const NO_FOLDER: &str = "This window shows no folder on a disk.";
pub const ONE_FILE: &str = "Select one file to copy its contents.";
pub fn copy_path_failed(err: &str) -> String {
    format!("{APP_NAME} could not copy the path:\n{err}")
}
pub fn copy_file_failed(err: &str) -> String {
    format!("{APP_NAME} could not copy the file's contents:\n{err}")
}

// The ignore list (Action Mode L, the Settings dialog).

pub const IGN_TITLE: &str = "Ignore list - Clipjump Rust";
pub const IGN_COL_NAME: &str = "Name";
pub const IGN_COL_KIND: &str = "Kind";
pub const IGN_KIND_PROGRAM: &str = "Program";
pub const IGN_KIND_CLASS: &str = "Window class";
pub const IGN_HINT: &str =
    "Copies made in these programs and windows aren't recorded, and Ctrl+V pastes as usual there.";
pub const IGN_PICKING: &str = "Click the window to ignore. Esc cancels.";
pub const IGN_PICK_CANCEL: &str = "Cancel";
pub const IGN_ADD_PROGRAM_TITLE: &str = "Add a program - Clipjump Rust";
pub const IGN_ADD_PROGRAM_PROMPT: &str = "The program's file name, such as KeePass.exe:";
pub const IGN_ADD_CLASS_TITLE: &str = "Add a window class - Clipjump Rust";
pub const IGN_ADD_CLASS_PROMPT: &str = "The window class name, such as Notepad:";
pub fn ign_pick_program(exe: &str) -> String {
    format!("Ignore the program {exe}")
}
pub fn ign_pick_class(class: &str) -> String {
    format!("Ignore windows of the class {class}")
}
pub const TOAST_IGNORE_SAVED: &str = "Ignore list saved";

// The Channel Organizer.

pub const ORG_TITLE: &str = "Channel Organizer - Clipjump Rust";
pub const ORG_COL_POS: &str = "#";
pub const ORG_COL_TAGS: &str = "Tags";
pub const ORG_KEYS: &str = "Enter: preview \u{00B7} Space: paste \u{00B7} Ctrl+H: edit \u{00B7} Alt+Up / Alt+Down: move \u{00B7} \
Alt+X / Alt+C: move or copy to a channel \u{00B7} Del: delete \u{00B7} Ctrl+F: find \u{00B7} Ctrl+N: new clip \u{00B7} \
Ctrl+J: join \u{00B7} Ctrl+O: open in paste mode \u{00B7} Alt+Enter: properties";
pub const ORG_MENU_NEW_CLIP: &str = "New c&lip...\tCtrl+N";
pub const ORG_MENU_JOIN: &str = "&Join\tCtrl+J";
pub const ORG_MENU_OPEN_PM: &str = "Open in paste m&ode\tCtrl+O";
pub const ORG_MENU_PROPERTIES: &str = "P&roperties\tAlt+Enter";
pub const ORG_NEW_CLIP_TITLE: &str = "New clip - Clipjump Rust";
/// Over the New clip box.
pub fn org_new_clip_prompt(id: u32, name: &str) -> String {
    format!("A new text clip at the top of channel {id} {{{name}}}:")
}
pub const ORG_JOIN_TEXT_ONLY: &str = "Select two or more text clips to join them.";
pub const ORG_EMPTY_CLIP: &str = "The clip is empty, so it wasn't added.";
/// Before deleting several clips.
pub fn org_delete_clips_prompt(n: usize) -> String {
    format!("Delete these {n} clips?")
}
/// After Open in paste mode without Ctrl held.
pub fn pm_starts_at_toast(channel: &str, k: usize) -> String {
    format!("{{{channel}}} Paste mode starts at clip {k}")
}
/// A clipboard format as people know it: standard formats by their Windows
/// names, registered ones (such as "HTML Format") as they are.
pub fn clipboard_format_label(name: &str) -> String {
    let Some(id) = crate::capture::standard_format_id(name) else { return name.to_string() };
    let known = match id {
        1 => "Text (ANSI)",
        2 => "Bitmap",
        3 => "Metafile picture",
        7 => "Text (OEM)",
        8 => "Device-independent bitmap",
        13 => "Text",
        14 => "Enhanced metafile",
        15 => "File list",
        16 => "Locale",
        17 => "Device-independent bitmap (V5)",
        _ => return name.to_string(),
    };
    known.to_string()
}
/// The Properties box of a clip (the Organizer's Alt+Enter).
#[allow(clippy::too_many_arguments)]
pub fn clip_properties(
    channel: u32,
    name: &str,
    k: usize,
    meta: &crate::model::ClipMeta,
    copied: &str,
    expires: Option<&str>,
    formats: &[(String, u64)],
) -> String {
    let mut t = format!("Channel {channel} {{{name}}}, clip {k}\n\n");
    t.push_str(&format!("Kind: {}\n", meta.kind.label()));
    t.push_str(&format!("Copied: {copied}\n"));
    t.push_str(&format!("From: {}\n", meta.source_exe.as_deref().unwrap_or("(not known)")));
    t.push_str(&format!("Size: {}\n", crate::list::human_size(meta.size)));
    t.push_str(&format!("Fixed: {}\n", if meta.fixed { "yes" } else { "no" }));
    if !meta.tags.is_empty() {
        t.push_str(&format!("Tags: {}\n", meta.tags));
    }
    if let Some(e) = expires {
        t.push_str(&format!("Deleted at: {e} (a copy from a sensitive program)\n"));
    }
    t.push_str("\nStored formats:");
    if formats.is_empty() {
        t.push_str(" none");
    }
    for (f, size) in formats {
        t.push_str(&format!("\n  {} ({})", clipboard_format_label(f), crate::list::human_size(*size)));
    }
    t
}
pub const ORG_NEW_TITLE: &str = "New channel - Clipjump Rust";
pub fn org_new_prompt(id: u32) -> String {
    format!("Channel {id}: name (start it with _ to protect it):")
}
/// A channel in the list: "1 - pit (3 clips)", "active" on the active one,
/// and its limits if it has any: "(3 clips, at most 10, 7 days)".
pub fn org_channel_label(id: u32, name: &str, n: usize, active: bool, limits: crate::model::Limits) -> String {
    format!("{id} - {name} ({}{}){}", clip_count(n), limits_suffix(limits), if active { ", active" } else { "" })
}
/// ", at most 10, 1 day" for a channel's limits; "" for none.
pub fn limits_suffix(limits: crate::model::Limits) -> String {
    let mut l = String::new();
    if limits.max_clips > 0 {
        l.push_str(&format!(", at most {}", limits.max_clips));
    }
    if limits.max_age_days > 0 {
        l.push_str(&format!(", {}", day_count(limits.max_age_days)));
    }
    l
}
fn day_count(n: u32) -> String {
    if n == 1 { "1 day".into() } else { format!("{n} days") }
}
/// The label over the clips; `&` is its access key.
pub fn org_clips_label(id: u32, name: &str, n: usize) -> String {
    format!("&Clips of channel {id} {{{}}}: {}", name.replace('&', "&&"), clip_count(n))
}
/// The label over the clips while a search filters them.
pub fn org_clips_label_found(id: u32, name: &str, shown: usize, n: usize) -> String {
    format!("&Clips of channel {id} {{{}}}: {shown} of {}", name.replace('&', "&&"), clip_count(n))
}
/// The position column: "3", "3, fixed", or "3, sensitive" for a copy from
/// a sensitive program that will be deleted.
pub fn org_position(k: usize, fixed: bool, expires: bool) -> String {
    if fixed {
        format!("{k}, fixed")
    } else if expires {
        format!("{k}, sensitive")
    } else {
        k.to_string()
    }
}
pub fn org_delete_channel_prompt(id: u32, name: &str, n: usize) -> String {
    format!(
        "Delete channel {id} {{{name}}} and its {}?\n\nThe channels after it move down one number. This can't be undone.",
        clip_count(n)
    )
}
pub const ORG_MENU_SET_ACTIVE: &str = "Make &active\tEnter";
pub const ORG_MENU_RENAME: &str = "&Rename...\tF2";
pub const ORG_MENU_UP: &str = "Move &up\tAlt+Up";
pub const ORG_MENU_DOWN: &str = "Move do&wn\tAlt+Down";
pub const ORG_MENU_DELETE_CHANNEL: &str = "&Delete channel...\tDel";
pub const ORG_MENU_NEW: &str = "&New channel...\tCtrl+Shift+N";
pub const ORG_MENU_EDIT: &str = "&Edit\tCtrl+H";
pub const ORG_MENU_MOVE: &str = "&Move to a channel...\tAlt+X";
pub const ORG_MENU_COPY: &str = "&Copy to a channel...\tAlt+C";
pub const ORG_MENU_LIMITS: &str = "&Limits...\tAlt+Enter";

// Channel limits (the Organizer's Limits...).

pub const LIMITS_TITLE: &str = "Limits - Clipjump Rust";
pub fn limits_prompt(id: u32, name: &str) -> String {
    format!("Channel {id} {{{name}}}")
}
pub const LIMITS_CHANNEL0: &str =
    "Fixed clips are never deleted, but count toward the number. Channel 0's limits are in the Settings too.";
pub const LIMITS_OTHER: &str = "Fixed clips are never deleted, but count toward the number.";
pub const FIELD_LIMIT_CLIPS: &str = "The number of clips to keep";
pub const FIELD_LIMIT_DAYS: &str = "The days to keep clips";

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

/// The Settings dialog and the Organizer ask before new limits delete clips.
pub fn confirm_limits(gone: usize, clips: usize, then: &str) -> String {
    let which = if gone == 1 { "1 clip".to_string() } else { format!("{gone} clips") };
    format!(
        "There are {} now. These limits delete {which} (the oldest; fixed clips stay).\n\nDelete them and {then}?",
        clip_count(clips)
    )
}
pub const THEN_SAVE_SETTINGS: &str = "save the settings";
pub const THEN_SET_LIMITS: &str = "set the limits";

/// A value in the dialog that isn't allowed; `what` names the field.
pub fn invalid_field(what: &str, err: &str) -> String {
    format!("{what} {err}.")
}

pub const FIELD_MAX_CLIPS: &str = "The number of clips to keep";
pub const FIELD_DELAY: &str = "The preview delay";
pub const FIELD_X: &str = "The preview's X position";
pub const FIELD_Y: &str = "The preview's Y position";
pub const FIELD_ACTION_MODE: &str = "The Action Mode key";
pub const FIELD_PITSWAP: &str = "The PitSwap key";
pub const FIELD_ONE_TIME_STOP: &str = "The one-time stop key";
pub const FIELD_HISTORY_KEY: &str = "The History key";
pub const FIELD_KEEP_DAYS: &str = "The days to keep the history";
pub const FIELD_ORGANIZER_KEY: &str = "The Channel Organizer key";
pub const FIELD_HOLD_CLIP_KEY: &str = "The Hold key";
pub const FIELD_COPY_FILE_PATH_KEY: &str = "The Copy file paths key";
pub const FIELD_COPY_FOLDER_PATH_KEY: &str = "The Copy folder path key";
pub const FIELD_COPY_FILE_DATA_KEY: &str = "The Copy file contents key";
pub const FIELD_MAX_AGE: &str = "The days to keep clips";
pub const FIELD_DISABLE_KEY: &str = "The Disable key";
pub const FIELD_INCOGNITO_KEY: &str = "The Incognito key";
pub const FIELD_QUICK_PASTE: &str = "Quick paste";
pub const QUICK_PASTE_ACTIVE: &str = "the active channel";

/// An entry of quick paste's channel list: "channel 3".
pub fn quick_paste_channel(c: u32) -> String {
    format!("channel {c}")
}
pub const FIELD_SENSITIVE_MINUTES: &str = "The minutes to keep copies from sensitive programs";
pub const FIELD_PREVIEW_FONT: &str = "The preview's text size";
pub const FIELD_PREVIEW_LINES: &str = "The preview's lines";
pub const FIELD_TEXT_EDITOR: &str = "The text editor";
pub const FIELD_IMAGE_EDITOR: &str = "The image editor";

/// The Settings dialog's line about the formats Z steps through: their names,
/// in order.
pub fn cycle_summary(names: &[&str]) -> String {
    const SHOWN: usize = 3;
    match names {
        [] => "No formats are chosen for Z.".into(),
        [one] => format!("Z in paste mode steps through: {one}."),
        _ if names.len() <= SHOWN => {
            let (last, rest) = names.split_last().unwrap_or((&"", &[]));
            format!("Z in paste mode steps through: {} and {last}.", rest.join(", "))
        }
        _ => format!("Z in paste mode steps through: {} and {} more.", names[..SHOWN].join(", "), names.len() - SHOWN),
    }
}

/// The Settings dialog's line about the ignore list.
pub fn ignore_summary(programs: usize, classes: usize) -> String {
    let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    match (programs, classes) {
        (0, 0) => "Copies are recorded in every program.".into(),
        (p, 0) => format!("Copies aren't recorded in {}.", plural(p, "program", "programs")),
        (0, c) => format!("Copies aren't recorded in {}.", plural(c, "kind of window", "kinds of window")),
        (p, c) => format!(
            "Copies aren't recorded in {} and {}.",
            plural(p, "program", "programs"),
            plural(c, "kind of window", "kinds of window")
        ),
    }
}

// Privacy (the Settings dialog's Privacy...).

pub const PRIVACY_TITLE: &str = "Privacy - Clipjump Rust";
pub const APPEARANCE_TITLE: &str = "Appearance - Clipjump Rust";
pub const THEME_SYSTEM: &str = "Like Windows' apps";
pub const THEME_LIGHT: &str = "Light";
pub const THEME_DARK: &str = "Dark";
/// `preview_theme = "same"`.
pub const PREVIEW_THEME_SAME: &str = "Same as Colors";
/// The Settings dialog's line about the privacy settings.
pub fn privacy_summary(
    keep_session: bool,
    skip_private: bool,
    patterns: usize,
    cards: bool,
    sensitive: usize,
    titles: usize,
    popups: bool,
) -> String {
    let mut parts = Vec::new();
    if !keep_session {
        parts.push("channel 0 starts empty".to_string());
    }
    if !skip_private {
        parts.push("copies marked private recorded".to_string());
    }
    match patterns {
        0 => {}
        1 => parts.push("1 pattern never recorded".into()),
        n => parts.push(format!("{n} patterns never recorded")),
    }
    if cards {
        parts.push("card numbers skipped".into());
    }
    match sensitive {
        0 => {}
        1 => parts.push("1 sensitive program".into()),
        n => parts.push(format!("{n} sensitive programs")),
    }
    match titles {
        0 => {}
        1 => parts.push("1 sensitive window title".into()),
        n => parts.push(format!("{n} sensitive window titles")),
    }
    if popups {
        parts.push("browser popups sensitive".into());
    }
    if parts.is_empty() {
        return "Clips are kept across restarts; copies marked private are skipped.".into();
    }
    let mut first = parts.remove(0);
    if let Some(c) = first.get(..1) {
        first = c.to_uppercase() + &first[1..];
    }
    parts.insert(0, first);
    format!("{}.", parts.join("; "))
}
/// A `never_record` line that isn't a valid pattern.
pub fn invalid_pattern(line: usize, err: &str) -> String {
    format!("Line {line} of the patterns {err}.")
}
/// A sensitive program line that isn't an exe name.
pub fn invalid_sensitive(line: usize, err: &str) -> String {
    format!("Line {line} of the sensitive programs {err}.")
}
/// A `sensitive_titles` line that isn't a valid title.
pub fn invalid_sensitive_title(line: usize, err: &str) -> String {
    format!("Line {line} of the sensitive window titles {err}.")
}

/// The dialog asks before fewer days delete history entries.
pub fn confirm_history_trim(n: usize, days: u32) -> String {
    let keep = if days == 0 { "Turning the history off".to_string() } else { format!("Keeping {days} days") };
    format!("{keep} deletes {} from the history.\n\nDelete them and save the settings?", entry_count(n))
}
/// The Settings dialog's default format list: "None" first.
pub const DEFAULT_FORMAT_NONE: &str = "None (as copied)";

pub const ALREADY_RUNNING: &str =
    "Clipjump Rust is already running.\n\nIts icon is in the notification area of the taskbar.";

pub const ABOUT_TITLE: &str = "About Clipjump Rust";
pub const ABOUT_TAGLINE: &str = "A clipboard manager for Windows.";
/// Who made it (decision 22): the author, and the original's author with its
/// link. README and NOTICE say the same.
pub const ABOUT_ATTRIBUTION: &str = "Made by droidgren\n\
<a href=\"https://droidgren.github.io\">droidgren.github.io</a> \u{2022} \
<a href=\"https://github.com/droidgren/clipjump-rs\">github.com/droidgren/clipjump-rs</a>\n\n\
Originally made by Avi Aryan\n\
<a href=\"https://github.com/aviaryan/Clipjump\">github.com/aviaryan/Clipjump</a>";
pub const ABOUT_LICENSE: &str = "Licensed under the Apache License 2.0.";
/// About's link to "Check for updates..." (`about::UPDATE_LINK`).
pub const ABOUT_CHECK_UPDATES: &str = "<a href=\"clipjump-rs:check-updates\">Check for updates...</a>";
pub const ABOUT_DETAILS_SHOW: &str = "Show details";
pub const ABOUT_DETAILS_HIDE: &str = "Hide details";

/// The commit this exe was built from (build.rs): a short hash, with
/// "-dirty" for uncommitted changes, or "unknown".
pub const COMMIT: &str = env!("CJRS_COMMIT");

/// About's details: "Build: 0.7.0 (abc1234)".
pub fn build_line() -> String {
    format!("Build: {VERSION} ({COMMIT})")
}

// Check for updates (only when chosen; decision 22).

pub const MENU_CHECK_UPDATES: &str = "Check for &updates...";
pub const TOAST_CHECKING_UPDATES: &str = "Checking for updates...";
pub const UPDATE_TITLE: &str = "Check for updates - Clipjump Rust";
pub fn update_available(version: &str) -> String {
    format!("Version {version} is available")
}
pub fn update_available_detail(current: &str) -> String {
    format!("You have version {current}.")
}
pub const UPDATE_LATEST: &str = "You have the latest version";
pub fn update_latest_detail(current: &str, latest: &str) -> String {
    if current == latest {
        format!("{APP_NAME} {current} is the latest release.")
    } else {
        format!("You have version {current}; the latest release is {latest}.")
    }
}
pub const UPDATE_OPEN_PAGE: &str = "Open the release page";
pub const UPDATE_FAILED: &str = "Could not check for updates";
pub const UPDATE_NO_RELEASE: &str = "No release of Clipjump Rust has been published yet.";
pub const UPDATE_RATE_LIMIT: &str =
    "GitHub turned the request down: too many requests from this network. Try again in an hour.";
pub fn update_http_status(status: u32) -> String {
    format!("GitHub answered with HTTP status {status}.")
}
pub const UPDATE_BAD_REPLY: &str = "GitHub's reply wasn't a release of Clipjump Rust.";
pub const UPDATE_TIMEOUT: &str = "GitHub didn't answer within 10 seconds.";
pub const UPDATE_NO_CONNECTION: &str = "Could not connect to GitHub. Check the network connection.";
pub const UPDATE_NOT_SECURE: &str = "Could not make a secure connection to GitHub.";
pub fn update_error_code(code: u32) -> String {
    format!("Could not reach GitHub (WinHTTP error {code}).")
}

pub const MODE_PORTABLE: &str = "portable (next to the exe)";
pub const MODE_APPDATA: &str = "per-user (%APPDATA%)";
pub const MODE_OVERRIDE: &str = "set by --data";

/// About's details: how this copy was installed (PLAN.md §3 v0.7).
pub const INSTALL_PORTABLE: &str = "Not installed (a portable exe)";
pub const INSTALL_FOR_YOU: &str = "Installed for you";
pub const INSTALL_FOR_ALL_USERS: &str = "Installed for all users";

/// About's details: whether paste mode works in programs running as
/// administrator (PLAN.md §3 v0.6).
pub const ADMIN_UI_ACCESS: &str =
    "Programs running as administrator: paste mode works there (installed for all users, UI access).";
pub const ADMIN_ELEVATED: &str =
    "Programs running as administrator: paste mode works there (Clipjump Rust runs as administrator too).";
pub const ADMIN_PASSTHROUGH: &str = "Programs running as administrator: Ctrl+V pastes as usual there. \
Paste mode works there when Clipjump Rust is installed for all users (see the README).";

pub const ERR_TITLE: &str = "Clipjump Rust - error";

pub const USAGE: &str = "Usage: clipjump-rs.exe [--debug] [--data <folder>] [--list] [--exit] [--version]\n\
Or, for the running Clipjump Rust: clipjump-rs.exe <command>\n\n\
--debug          write a log file to the data folder\n\
--data <folder>  keep settings and data in <folder>\n\
--list           print the stored clips' details (not their contents) and exit\n\
--exit           ask the running Clipjump Rust to exit, and wait for it\n\
--version        print the version and the commit it was built from\n\n\
Commands (<channel> is a number or \"active\"):\n\
--paste <channel> <n>    paste clip n (1 = the newest) into the window in front\n\
--add <text>             add a text clip to the active channel; --add - reads it from the input\n\
--channel <n>            make channel n the active one\n\
--clear <channel>        delete the channel's clips that aren't fixed\n\
--clear-all <channel>    delete all of the channel's clips";

/// The history line of --list: "History: 12 entries, 3.4 KB".
pub fn list_history(n: usize, size: &str) -> String {
    format!("History: {}, {size}", entry_count(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The letter after `&`, lowercase: the key that picks a menu item.
    fn access_key(item: &str) -> char {
        let at = item.find('&').unwrap_or_else(|| panic!("{item:?} has no access key"));
        item[at + 1..].chars().next().unwrap().to_ascii_lowercase()
    }

    #[test]
    fn tray_menu_access_keys_are_unique() {
        // A key two items share only moves between them; it picks neither.
        let menus: [&[&str]; 2] = [
            &[
                MENU_ACTION_MODE,
                MENU_HISTORY,
                MENU_ORGANIZER,
                MENU_SETTINGS,
                MENU_OPEN_DATA_FOLDER,
                MENU_RUN_AT_STARTUP,
                MENU_INCOGNITO,
                MENU_DISABLE,
                MENU_CLEAR_HISTORY,
                MENU_DELETE_ALL_CLIPS,
                MENU_MAINTENANCE,
                MENU_CHECK_UPDATES,
                MENU_ABOUT,
                MENU_EXIT,
            ],
            &[MENU_COMPACT, MENU_BACKUP, MENU_RESTORE],
        ];
        for items in menus {
            let mut seen = std::collections::HashMap::new();
            for item in items {
                if let Some(other) = seen.insert(access_key(item), item) {
                    panic!("{item:?} and {other:?} share an access key");
                }
            }
        }
    }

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
        assert_eq!(pm_details(false, "", None, None), None);
        assert_eq!(pm_details(true, "", None, None).as_deref(), Some("Fixed"));
        assert_eq!(
            pm_details(true, "a b", Some("UPPERCASE"), None).as_deref(),
            Some("Fixed \u{00B7} Tags: a b \u{00B7} Format: UPPERCASE")
        );
        assert_eq!(pm_details(false, "", None, Some(0)).as_deref(), Some("Deleted in 1 min"));
        assert_eq!(on_clipboard_toast("Default", 3), "{Default} Clip 3 is on the clipboard");
        assert_eq!(export_name(2), "Clipjump Rust export 2");
    }

    #[test]
    fn channel_strings() {
        assert_eq!(channel_active_toast(2, "pit"), "Channel 2 {pit} is active");
        assert_eq!(moved_toast("pit", true), "Clip copied to {pit}");
        assert_eq!(all_deleted_toast("Default", 1), "All 1 clip in {Default} deleted");
        assert_eq!(choose_prompt("{Default} Clip 3 of 9", false), "{Default} Clip 3 of 9: move it to");
        assert_eq!(channel_label(1, "pit"), "1 - pit");
        assert_eq!(action_channels(["Default", "pit", "_x"], 1), "Channels: 0 Default \u{00B7} [1 pit] \u{00B7} 2 _x");
        assert!(action_menu(true, false, false).contains("D\tDisable"));
        assert!(action_menu(false, true, true).contains("D\tEnable"));
        assert!(action_menu(false, true, true).contains("I\tIncognito off"));
        assert!(action_menu(true, false, false).contains("I\tIncognito on"));
        assert!(tray_tip_once("Default", 2).ends_with("(one-time stop)"));
        assert!(tray_tip_once("Default", usize::MAX).encode_utf16().count() < 128);
    }

    #[test]
    fn history_strings() {
        use crate::model::Kind;
        assert_eq!(history_label(Kind::Text, "  a\r\n\tb  "), "a b");
        assert_eq!(history_label(Kind::Text, " \n "), PM_BLANK);
        assert_eq!(history_label(Kind::Files, "2 items in C:\\Docs\na.txt\nb"), "2 items in C:\\Docs: a.txt, b");
        assert!(history_label(Kind::Text, &"x".repeat(300)).ends_with(PM_MORE));
        assert_eq!(history_status(2, 2, "1 KB").lines().next(), Some("2 entries, 1 KB"));
        assert_eq!(history_status(1, 3, "1 KB").lines().next(), Some("1 of 3 entries, 1 KB in all"));
        assert!(confirm_history_trim(1, 0).starts_with("Turning the history off deletes 1 entry"));
        assert!(PM_HELP.contains("F: search"));
        assert!(action_menu(true, false, false).contains("H\tHistory"));
        assert!(action_menu(true, false, false).contains("O\tChannel Organizer"));
        assert!(PM_HELP.contains("H: edit"));
    }

    #[test]
    fn m8_strings() {
        assert_eq!(ignore_summary(0, 0), "Copies are recorded in every program.");
        assert_eq!(ignore_summary(1, 2), "Copies aren't recorded in 1 program and 2 kinds of window.");
        assert_eq!(org_channel_label(1, "pit", 1, true, Default::default()), "1 - pit (1 clip), active");
        let l = crate::model::Limits { max_clips: 10, max_age_days: 1 };
        assert_eq!(org_channel_label(2, "w", 3, false, l), "2 - w (3 clips, at most 10, 1 day)");
        assert_eq!(org_clips_label(0, "a&b", 2), "&Clips of channel 0 {a&&b}: 2 clips");
        assert_eq!(org_position(3, true, true), "3, fixed");
        assert_eq!(org_position(3, false, true), "3, sensitive");
        assert!(hold_keys("Ctrl+V", "Default").starts_with("Ctrl+V: paste it \u{00B7} Insert: record it in {Default}"));
    }

    #[test]
    fn cycle_summary_names_up_to_three() {
        assert_eq!(cycle_summary(&[]), "No formats are chosen for Z.");
        assert_eq!(cycle_summary(&["A"]), "Z in paste mode steps through: A.");
        assert_eq!(cycle_summary(&["A", "B", "C"]), "Z in paste mode steps through: A, B and C.");
        assert_eq!(cycle_summary(&["A", "B", "C", "D", "E"]), "Z in paste mode steps through: A, B, C and 2 more.");
    }

    #[test]
    fn preview_body_short_text_is_unchanged() {
        assert_eq!(preview_body("hello", false, 12), "hello");
        assert_eq!(preview_body("a\r\nb\r\n", false, 12), "a\nb\n");
        assert_eq!(preview_body("hello", true, 12), "hello\u{2026}");
    }

    #[test]
    fn footer_and_ago() {
        assert_eq!(ago(-5_000), "just now");
        assert_eq!(ago(59_999), "just now");
        assert_eq!(ago(60_000), "1 minute ago");
        assert_eq!(ago(59 * 60_000), "59 minutes ago");
        assert_eq!(ago(60 * 60_000), "1 hour ago");
        assert_eq!(ago(47 * 3_600_000), "1 day ago");
        assert_eq!(ago(48 * 3_600_000), "2 days ago");
        assert_eq!(ago(31 * 86_400_000), "1 month ago");
        assert_eq!(ago(800 * 86_400_000), "2 years ago");
        assert_eq!(pm_footer(Some("notepad.exe"), 300_000), "Copied in notepad.exe, 5 minutes ago");
        assert_eq!(pm_footer(None, 0), "Copied just now");
        assert_eq!(pm_footer(Some(""), 0), "Copied just now");
    }

    #[test]
    fn preview_body_blank() {
        assert_eq!(preview_body(" \r\n\t ", false, 12), PM_BLANK);
        assert_eq!(preview_body("", true, 12), PM_BLANK);
    }

    #[test]
    fn preview_body_limits_lines_and_chars() {
        let many: String = (0..30).map(|i| format!("line {i}\n")).collect();
        let b = preview_body(&many, false, 12);
        assert_eq!(b.lines().count(), 12);
        assert!(b.ends_with("line 11\u{2026}"), "{b}");
        let b = preview_body(&many, false, 3);
        assert_eq!(b, "line 0\nline 1\nline 2\u{2026}");
        assert_eq!(preview_body(&many, false, 0), "line 0\u{2026}");

        let long = "\u{e9}".repeat(PREVIEW_CHARS + 10);
        let b = preview_body(&long, false, 12);
        assert_eq!(b.chars().count(), PREVIEW_CHARS + 1);
        assert!(b.ends_with('\u{2026}'));

        // A cut right after spaces doesn't leave them before the ellipsis.
        let spaced = format!("{}{}", "x".repeat(PREVIEW_CHARS - 2), "     tail");
        assert!(preview_body(&spaced, false, 12).ends_with("x\u{2026}"));
    }

    #[test]
    fn m12_strings() {
        assert_eq!(
            privacy_summary(true, true, 0, false, 0, 0, false),
            "Clips are kept across restarts; copies marked private are skipped."
        );
        assert_eq!(
            privacy_summary(false, true, 2, true, 1, 0, false),
            "Channel 0 starts empty; 2 patterns never recorded; card numbers skipped; 1 sensitive program."
        );
        assert_eq!(privacy_summary(true, true, 1, false, 0, 0, false), "1 pattern never recorded.");
        assert_eq!(privacy_summary(true, false, 0, false, 0, 0, false), "Copies marked private recorded.");
        assert_eq!(privacy_summary(true, true, 0, false, 0, 1, false), "1 sensitive window title.");
        assert_eq!(
            privacy_summary(true, true, 0, false, 2, 3, true),
            "2 sensitive programs; 3 sensitive window titles; browser popups sensitive."
        );
        assert_eq!(privacy_summary(true, true, 0, false, 0, 0, true), "Browser popups sensitive.");
        assert_eq!(
            confirm_delete_all(3, 1, 0),
            "Delete all 3 clips in the channel?\n\nThe channels stay. This can't be undone."
        );
        assert!(confirm_delete_all(5, 2, 2).starts_with("Delete all 5 clips in all 2 channels, fixed ones too?"));
        assert!(confirm_limits(1, 4, THEN_SET_LIMITS).contains("delete 1 clip (the oldest"));
        assert_eq!(menu_with_key("&Disable", Some("Ctrl+Alt+D")), "&Disable\tCtrl+Alt+D");
        assert_eq!(menu_with_key("&Disable", None), "&Disable");
        assert!(not_recorded_toast(crate::capture::NeverRecord::Pattern(2)).contains("pattern 2"));
    }
}
