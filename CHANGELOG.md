# Changelog

All notable changes to Clipjump Rust are listed here, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Version 0.1.0 is the first; it covers milestones M0–M4. Version 0.2.0 adds M5, and 0.3.0 adds M6 (see [PLAN.md](PLAN.md) §9).

## [Unreleased]

## [0.3.0] - 2026-12-16

Channels: Up and Down in paste mode, move, copy and delete all, protected channels, PitSwap and one-time stop, with Action Mode and global hotkeys. Built in milestone M6.

### M6: channels and Action Mode (2026-12-16)

#### Added
- **Channels.** Copies go to the active channel, and paste mode opens on it. In paste mode, Up and Down switch to the next and previous channel (they wrap around), and each channel remembers its position. Channel 0 is "Default"; only it is limited by `max_clips`.
- **X in paste mode** now steps through Cancel, Delete, **Move**, **Copy** and **Delete all**. Move and Copy open a list of channels when you release Ctrl, with "(a new channel)" at the end; the clip goes in newest, with its fixed mark and tags. Delete all asks Y or N first and deletes fixed clips too.
- **Protected channels:** a channel whose name starts with `_` beeps and asks before recording a copy: Y records it, N or Esc doesn't, Insert records it in channel 0.
- **Action Mode** (Ctrl+Shift+A, or Action Mode in the tray menu): 0–9 switch to a channel (the number after the last makes a new one), P PitSwap, T one-time stop, D disable or enable, R rename the active channel, E Settings, F2 the paste-mode keys, Esc close. It shows the channels, the active one in brackets, and works while Clipjump Rust is disabled.
- **PitSwap** switches to the channel named `pit` and back.
- **One-time stop** doesn't record the next copy; the tray icon is grey until then, and pressing T again cancels it.
- **Settings:** `[hotkeys]` with `action_mode`, `pitswap` and `one_time_stop`, also in the Settings dialog ("Keys that work in any program"). A key that another program has gives a note, and is tried again when the settings are saved or reloaded.
- `--list` prints every channel.

#### Changed
- Notes from applying the settings (a hotkey in use, Run at startup failing) show together with "Settings reloaded" or the startup notes, instead of replacing each other.

## [0.2.0] - 2026-12-16

Paste formats and the rest of paste mode within one channel: Z and the Common Formats window, fixed clips, tags, move to top, export, multi-paste and the key list. Built in milestone M5.

### M5: paste formats and the rest of paste mode (2026-12-15)

#### Added
- **Paste formats.** In paste mode, Z changes the format the clip is pasted in, and the preview shows the result. By default Z steps through Common Formats, Trim formatting and Sentence case, then back to none. The format lasts until you change it.
  - **Common Formats** opens a window when you release Ctrl. Choose any format and see the result; edit the text before pasting; "Apply, then choose another" chains formats. Choosing None for unedited text pastes the clip with its formatting. The window remembers the format and the search text until Clipjump Rust exits.
  - The formats: Trim formatting, Trim white space, Sentence case, lowercase, UPPERCASE, Numbered list, HTML list, BBCode list, DeHTML, UnHTML and Regex replace (in Common Formats only).
  - Formats change text clips only, and a formatted paste is plain text. An image, a file list or the "Clipboard" entry is pasted unchanged, with a note in the preview.
- **Space** fixes the clip at its position: new copies and moved clips go around it. Fixed clips are never deleted by `max_clips`.
- **Q** moves the clip to the top (the first place that isn't fixed).
- **T** opens a window to tag the clip. The preview shows a clip's tags.
- **S** puts the clip on the clipboard without pasting it.
- **E** exports the clip to `Documents\Clipjump Rust export N.txt`, or `.png` for an image. A file list is exported as its paths.
- **Enter** pastes the clip and keeps paste mode open, to paste several clips in a row.
- **F1** shows the paste-mode keys.
- **Settings:** `default_format` (the format paste mode starts with), `revert_format` (go back to it after each paste) and `cycle_formats` (the formats Z steps through). The Settings dialog has the first two.
- `--list` shows which clips are fixed, and their tags.

#### Changed
- Ctrl+Z, Ctrl+Q, Ctrl+S, Ctrl+E, Ctrl+T and Ctrl+F1 can no longer be the trigger, because Z, Q, S, E, T and F1 are now paste-mode keys. A settings file with one of them gives a note naming the line.
- The duplicate check compares a copy with the newest clip that isn't fixed.

## [0.1.0] - 2026-12-15

The first version: Clipjump Rust records what you copy and pastes it back through paste mode, with settings and a tray menu. Built in milestones M0–M4, listed below.

### M4: settings and tray (2026-12-15)

#### Added
- **Settings file** `clipjump-rs.toml`, next to the data. The first start writes it with a comment explaining every setting. Clipjump Rust reloads it a few seconds after you save it. If a value is wrong, a note names the line and the settings in effect stay; a misspelt setting name gets a note too.
- **Settings dialog** (tray menu > Settings...). Saving from it keeps your comments in the file. It asks before a lower clip limit deletes clips.
- **Tray menu:** Settings, Edit settings file (opens it in Notepad), Reload settings, Open data folder, Run at startup, Disable, About, Exit.
- **Disable** stops recording copies and leaves Ctrl+V alone until you choose it again. The tray icon turns grey and its tooltip says "(disabled)".
- **Run at startup** starts Clipjump Rust when you log on. A copy that was moved starts from its new folder.
- **Settings:**
  - `max_clips`: the most clips to keep; the oldest are deleted first (no limit by default).
  - `store_duplicates`: record a copy identical to the newest clip.
  - `copy_toast` and `copy_beep`: the note and a short tone after each copy. The tone is the original's 1500 Hz beep, and it plays even with no Windows sound scheme.
  - `ignore_apps`: programs whose copies are never recorded. It lists the original Clipjump by default, as before.
  - `trigger`: the key that opens paste mode with Ctrl, such as "Ctrl+B" instead of Ctrl+V. It takes effect at once.
  - `preserve_position`: start paste mode on the clip pasted last (on by default, as before).
  - `preview_anchor`: show the preview by the mouse, below the text cursor, or at a fixed position (`preview_x`, `preview_y`).
  - `preview_delay_ms`: wait before showing the preview.

### M3: images, files and rich text (2026-12-15)

#### Added
- **Images** are recorded: screenshots, pictures copied from a browser, selections in Paint. Paste mode shows a picture of the clip with its size ("Image, 1920 × 1080"), and pasting puts it back both as PNG (keeps transparency) and as a plain bitmap, so Paint and other older programs can paste it too.
- **Files and folders** copied in Explorer are recorded. The preview lists their names and the folder they are in ("2 items in C:\Docs"). Pasting a file clip always copies the files, even if you cut them: an older clip never moves files away from where they are. A cut followed straight away by Ctrl+V still moves them, as usual.
- **Formatted text** keeps its formatting: the HTML and RTF versions that Word, browsers and mail programs put on the clipboard are stored with the text and pasted back, in the order the program offered them. Copying the same words again with other formatting doesn't add a clip; the newest clip takes the new formatting.
- With `--debug`, the log lists the names of the formats on the clipboard at each change (never their contents).
- Copying the same picture again isn't recorded twice, even if it arrives in a different format.

#### Changed
- Text copied together with a picture of it, such as cells from Excel, is recorded as text. The picture isn't read, because Excel can take seconds to produce it.
- The "Clipboard" entry for something that wasn't recorded now appears only for content marked private, unusual formats, or what was on the clipboard at startup.

### M2: paste mode for text (2026-12-15)

#### Added
- **Paste mode.** Hold Ctrl and tap V to see the newest clip in a preview by the mouse. Release Ctrl to paste it. A quick Ctrl+V tap pastes as usual.
  - V moves to older clips and C to newer ones, both wrapping around. A jumps to the newest clip; 1–9 jump that many clips, and `-` flips their direction.
  - X switches to Cancel: release Ctrl to close without pasting. X again switches to Delete: release Ctrl to delete the clip shown.
  - Holding Shift when you release Ctrl pastes the clip and then deletes it (pop).
  - The next paste mode starts on the clip you pasted last, until you copy something new.
- If the clipboard holds something that wasn't recorded, paste mode starts on an extra "Clipboard" entry that pastes it unchanged. Examples: a password from a password manager, an image, or whatever was there when the app started. Its contents are never shown.
- The clipboard is written only when you paste, and not at all when it already holds the chosen clip. Browsing and cancelling leave it untouched.
- Ctrl+Shift+V and AltGr+V are left alone. So is Ctrl+V in programs running as administrator: Windows doesn't let a program that isn't elevated paste there. Paste mode for those windows is planned for M9.
- Paste mode closes without pasting if the session is locked, or if Windows hides the Ctrl release (for example on the Ctrl+Alt+Del screen).
- The app checks every few seconds that its keyboard hook is still installed, and reinstalls it if Windows removed it.

### M1: capture text and persist (2026-12-15)

#### Added
- Every text copy is stored in a database (`data\clipjump-rs.db`), and a short "Transferred to Clipjump Rust {Default}" note appears by the mouse.
- Copying the same text as the newest clip again doesn't add a second copy.
- Copies that the source app marks as private are not recorded; password managers such as KeePass mark passwords this way.
- Clipboard changes made by the original Clipjump are ignored.
- The tray tooltip shows the number of clips.
- `--list` prints the stored clips' number, date, kind, size and source app (never their contents). It works while the app is running.
- Uses Windows' own SQLite (`winsqlite3.dll`). A `bundled-sqlite` build option compiles SQLite in instead.

### M0: skeleton (2026-12-14)

#### Added
- A single small exe with no installer and no runtime dependencies (static C runtime).
- Tray icon with About and Exit. It comes back when Explorer restarts.
- One instance per Windows session; starting it again tells you it is already running.
- Portable by default: settings and data next to the exe, or in `%APPDATA%\clipjump-rs` when the exe folder isn't writable. `--data <folder>` overrides both.
- `--debug` writes a log file. Clip contents never go to the log.
- New icon, version information, README, Apache-2.0 license and NOTICE crediting the original Clipjump by Avi Aryan.
