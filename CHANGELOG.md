# Changelog

All notable changes to Clipjump Rust are listed here, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Version 0.1.0 is the first; it covers milestones M0–M4. Version 0.2.0 adds M5, 0.3.0 adds M6, 0.4.0 adds M7, 0.5.0 adds M8, and 0.6.0 adds M9 and M10, 0.7.0 adds M11, 0.8.0 adds M12, 0.9.0 adds M13, 0.10.0 adds M14 (see [PLAN.md](PLAN.md) §9).

## [Unreleased]

## [0.11.0] - 2026-12-21

Settings for password managers in the browser, and colors for the preview of their own. The database stays as 0.10.0 left it; the settings file gets `sensitive_titles`, `sensitive_browser_popups` and `preview_theme` when the Settings dialog saves.

### Added
- **`sensitive_titles`** and **`sensitive_browser_popups`** (`[capture]`, in Settings > Privacy...), for password managers in the browser, such as Bitwarden's extension, which can't mark their copies as private. A copy made while the window in front has a title containing one of the `sensitive_titles` (case doesn't matter), or, with `sensitive_browser_popups`, made in an extension's popup in Chrome, Edge, Brave, Vivaldi or Opera, is handled like one from `sensitive_apps`: deleted after `sensitive_minutes` and never kept in the history. For Bitwarden: `sensitive_titles = ["Bitwarden"]` covers its pop-out window and the web vault, and `sensitive_browser_popups = true` its toolbar popup, which has no title. The log gives only the number of titles, never a title.
- **`preview_theme`** (`[appearance]`, in Settings > Appearance... as "Preview colors"): the colors of the preview, the notes by the mouse and the search box, apart from the title bars and lists. `"same"` (the default) follows `theme` as before; `"system"`, `"light"` or `"dark"` choose. `theme = "light"` with `preview_theme = "dark"` gives light title bars and a dark preview. It applies as soon as the settings are saved.

### Fixed
- **Settings dialog:** the label of the Hold clip key was cut off ("Hold (copy, don't"). It now reads "Hold clip".

### Changed
- README: rewritten and reorganized, with screenshots (`docs/screenshots`). The Size section is gone; the list of DLLs the exes may import is now only in `tools\release\check-imports.ps1`.
- A website, https://droidgren.github.io/clipjump-rs/, published from `site/` with GitHub Pages; the release notes link to it.
- **Appearance dialog:** "Colors" now sets the title bars and lists; the preview follows it unless "Preview colors" says otherwise.

## [0.10.1] - 2026-12-18

Fixes found by running M14's manual checks in Windows Sandbox, and a setting for copies marked private. The database stays as 0.10.0 left it; the settings file gets `skip_private` when the Settings dialog saves.

### Added
- **`skip_private`** (`[capture]`, on by default), in Settings > Privacy... as "Never record a copy its program marks as private". Copies that their program marks as private, as password managers do, have never been recorded (since 0.1.0); turning this off records them too.

### Fixed
- **Installing for all users failed the first time on a computer** ("could not be signed on this computer", exit code 2), and worked when run again. On a computer where nothing had used the computer's certificate store before, the setup's signing step couldn't find the certificate it had just made, so it couldn't delete its key. That failed run also left the key behind, unused and not trusted, until the next run of the setup. The setup now finds and deletes the certificate and its key through Windows' certificate store directly, and checks that they are gone. Every setup since 0.6.0 had this.
- **Tray menu keys:** each item has its own underlined letter, so pressing it chooses the item. Maintenance is now T (it shared M with Action Mode), Open data folder F (it shared D with Disable) and Run at startup R (it shared S with Settings).

### Changed
- The installer check in Windows Sandbox (`tools\sandbox\test-installer.ps1`) installs for all users on the fresh computer first, the case it missed.

## [0.10.0] - 2026-12-18

Polish and accessibility: dark mode, screen readers hear the preview, settings for the preview, and backing up, restoring and compacting the database. Built in milestone M14. The database stays as 0.8.0 left it; the settings file gets an `[appearance]` section when the Settings dialog saves.

### M14: polish and accessibility (2026-12-18)

#### Added
- **Dark mode:** `[appearance] theme` is `"system"` (the default: Windows' light or dark setting for apps, followed as it changes), `"light"` or `"dark"`. The preview, the notes by the mouse, paste mode's questions and the search box have a light and a dark palette; dialogs get dark title bars and dark lists in dark mode. Their other parts, menus, message boxes and About stay light.
- **Screen readers** (Narrator, NVDA, JAWS) are told what the preview and the notes show, with a UI Automation notification, while the focus stays in the program you paste into. Windows' UI Automation library is loaded only when a screen reader is running.
- **Preview settings:** `preview_font_size` (0 = Windows' size, or 6–36 points), `preview_lines` (12, up to 40) and `preview_footer` (on: a last line with the program the clip was copied in and how long ago, also under search matches).
- **Settings > Appearance...**, a dialog for the four `[appearance]` settings.
- **Tray > Maintenance:** **Compact database** (`VACUUM`, with the size before and after), **Back up...** (a copy of the database, made while it runs, with `VACUUM INTO`) and **Restore...** (checks the file, says what it holds, asks, then restarts with it and keeps the old database as `clipjump-rs.db.before-restore`). Back up and Restore need SQLite 3.27 or later.
- About > "Show details" gives the database's size.
- `--after <pid>`: wait for that process to end before starting (Restore's restart).

#### Changed
- **The preview is light** on a light Windows, as `theme = "system"` follows Windows; `theme = "dark"` keeps the colors it had.
- The exe imports `dwmapi.dll` and `uxtheme.dll` too (Windows' own), for dark title bars and lists.
- The exe grew by 38 KB, to 1,073.0 KB.

## [0.9.0] - 2026-12-18

Power-user paste: quick paste keys, commands for the running copy from the command line, joining clips, and finding, adding and inspecting clips in the Channel Organizer. Built in milestone M13. The database and the settings file stay as 0.8.0 left them.

### M13: power-user paste (2026-12-18)

#### Added
- **Quick paste** (`quick_paste`, none by default): the modifiers you choose, such as Ctrl+Alt+Shift, with 1–9 (or the numpad's) paste that clip at once, without paste mode; 1 is the newest. `quick_paste_channel` (`"active"`) can name another channel. They need Ctrl or Alt, and can't be Ctrl+Alt alone (AltGr types characters with digits on many keyboards), use Win, or make a key another hotkey has. The keys are given back while Clipjump Rust is disabled. In the Settings dialog under Paste mode.
- **Commands for the running copy:** `--paste <channel> <n>`, `--add <text>` (`--add -` reads the text from the input), `--channel <n>`, `--clear <channel>` (the clips that aren't fixed) and `--clear-all <channel>`, where `<channel>` is a number or `active`. They answer with an exit code (0 done, 1 not running, 2 a wrong command, 3 no such channel or clip, 4 not now, 5 failed) and print errors to the console. The log records each command and its numbers, never the text. The UI-access copy installed for all users takes them only from a program with UI access.
- **J in paste mode** joins the next older clip to the one shown, and again the one after. The preview shows them one per line, oldest first; releasing Ctrl (or Enter) pastes them as one text and keeps it as a new clip. Only text clips join.
- **Channel Organizer:**
  - **Find** (Ctrl+F) filters the clips by their text, tags and program as you type.
  - **New clip...** (Ctrl+N) adds a text you type.
  - **Join** (Ctrl+J) adds the selected text clips as one new clip, oldest first.
  - **Open in paste mode** (Ctrl+O) closes the Organizer and opens paste mode on the clip, in the program used before.
  - **Properties** (Alt+Enter on a clip): when and where it was copied, its size and its stored formats with their sizes.
  - Several clips can be selected (Ctrl+A, Shift, Ctrl); Delete and Join take them all.
- README: a Command line section.

#### Changed
- The trigger can't be Ctrl+J any more, since J is a paste-mode key. A settings file with `trigger = "Ctrl+J"` is reported and Ctrl+V used.
- The Organizer's Delete asks first when several clips are selected.
- Argument errors are printed to the console when the command line holds one of the new commands, instead of shown in a window.
- The exe grew by 42 KB, to 1,035.0 KB.

## [0.8.0] - 2026-12-18

Privacy and retention: limits by number and age for every channel, copies that are never recorded, programs whose copies are deleted after a few minutes, keys for Disable and Incognito, clearing the history or every clip from the tray, and deleted clips wiped from the database file. Built in milestone M12.

**The database becomes version 3.** Once 0.8.0 has opened it, 0.7.0 and older refuse it as made by a newer Clipjump Rust. Keep a copy of the data folder if you may go back.

### M12: privacy and retention (2026-12-18)

#### Added
- **Limits for every channel:** how many clips it keeps, and for how many days. Channel 0's are the settings `max_clips` and the new `max_age_days`; any other channel's are set in the Channel Organizer with **Limits...** (Alt+Enter on a channel, or its right-click menu), none by default. The Organizer's channel list shows them. Before new limits delete clips, the Organizer and the Settings dialog say how many and ask. Fixed clips are never deleted.
- **`keep_session`** (on by default): turned off, channel 0 starts with only its fixed clips, as the original's option.
- **Copies never to record:** `never_record`, regular expressions such as `"^sk-[A-Za-z0-9]{20,}"`, and `skip_card_numbers` (off by default), for a copy that is only a payment card number. Neither is recorded nor kept in the history, and neither uses up one-time stop. Insert in hold clip refuses them with a note. The log names only the number of the pattern.
- **Sensitive programs:** copies made in a program on `sensitive_apps` are deleted after `sensitive_minutes` (5) and never kept in the history. Paste mode's details say "Deleted in N min", the Organizer says "sensitive" and `--list` gives the time. Fixing such a clip keeps it.
- **Keys for Disable and Incognito** (`[hotkeys] disable`, `incognito`, none by default). Disable's works while disabled. **Action Mode I** turns incognito on or off.
- **Clear history...** and **Delete all clips...** in the tray menu. Each says how many and asks first; Delete all clips empties every channel, fixed clips too, and keeps the channels.
- **Secure delete:** deleted clips and history entries are overwritten in the database, and its log is emptied after each delete, so their text doesn't stay in `clipjump-rs.db` or `clipjump-rs.db-wal`. It costs about 4 % per capture. Clips deleted before 0.8.0 may stay in the file's free space until a later version compacts it.
- The Settings dialog's **Privacy...** button opens a dialog for `keep_session`, the patterns, card numbers and sensitive programs, with a one-line summary beside it.
- README: a Privacy section.

#### Changed
- The tray menu shows the keys of Action Mode, History, Channel Organizer, Incognito and Disable.
- The Settings dialog has "Delete after N days" by the clip limit and the two new keys. To make room, "Run at startup" is a checkbox without a group, and the key rows are closer together.
- `--list` shows each channel's limits.
- **About** is laid out anew: "Made by droidgren" with links to droidgren.github.io and the project, then "Originally made by Avi Aryan" with the original's GitHub page. The SourceForge link is gone.
- The hourly tidy-up also applies the channels' limits.
- The exe grew by 34 KB, to 993.0 KB.

## [0.7.0] - 2026-12-18

The first public release: built and checked on GitHub, with a draft release for each tag, the commit in About, About crediting both authors, and a check for updates that runs only when you choose it. Built in milestone M11.

### M11: release pipeline (2026-12-18)

#### Added
- **Check for updates...** in the tray menu and in About. It asks GitHub for the latest published release only when you choose it (never at startup or in the background), sends nothing about you (the User-Agent is `clipjump-rs/<version>`), and gives up after 10 seconds. If there is a newer version, "Open the release page" opens it.
- `--version` prints the version and the commit it was built from, such as `Clipjump Rust 0.7.0 (abc1234)`. About > "Show details" starts with the same `Build:` line.
- **CI on GitHub Actions** for every push to `main` and every pull request: formatting, clippy on the three builds, the tests with and without bundled SQLite, the setup build, a check that the exes import only the allowed system DLLs (`tools\release\check-imports.ps1`), and the sizes in the run's summary.
- **Releases from tags:** pushing `vX.Y.Z` checks it against `Cargo.toml`, `Cargo.lock` and this changelog (`tools\release\check.ps1`), builds and tests again, and makes a draft GitHub Release with `clipjump-rs-X.Y.Z-portable.zip`, `clipjump-rs-setup-X.Y.Z.exe` and `SHA256SUMS.txt` (`tools\release\package.ps1`). `tools\release\bump.ps1 X.Y.Z` sets a new version.
- `rust-toolchain.toml` pins Rust 1.100, and Dependabot proposes updates to the actions and crates monthly.

#### Changed
- **About** now says "Clipjump Rust by droidgren", with links to github.com/droidgren and the project, and "Originally made by Avi Aryan in AutoHotkey", with the original's links. The README and NOTICE say the same and still say it is unofficial and not affiliated with the original author.
- The exe's details name droidgren as company and in the copyright, and Settings > Apps shows droidgren as the publisher and links to the project.
- Inside, `src/app.rs` is split into the modules of `src/app/`, with no change in behaviour.
- The exe grew by 14 KB, to 959.0 KB, and imports `winhttp.dll` for the update check.

## [0.6.0] - 2026-12-17

Installing: a setup that installs Clipjump Rust just for you, without administrator rights, or for all users, where paste mode also works in programs running as administrator. For that, the copy for all users has UI access and is signed on your own computer with a key that is destroyed right away. Built in milestones M9 and M10.

### M10: installer (2026-12-17)

#### Added
- **A setup**, `clipjump-rs-setup-<version>.exe` (NSIS, 558 KB), that installs Clipjump Rust **just for you**, without administrator rights, in `%LOCALAPPDATA%\Programs\Clipjump Rust`, or **for all users**, with one UAC prompt, in `C:\Program Files\Clipjump Rust`, where paste mode also works in programs running as administrator. It adds a Start menu entry and an entry in Settings > Apps, and can start Clipjump Rust when it is done. The setup always starts as you and runs only the machine-wide steps as administrator, so it works where Windows asks for a separate administrator account.
- **Signed on your computer.** For all users, the setup makes a new code-signing certificate on the computer, signs the installed exe with it, trusts the certificate and deletes the certificate's key, so nothing else can ever be signed with it. Each update makes a new one; uninstalling stops trusting it.
- Updates in place, in the way it was installed, without asking again; a running Clipjump Rust is asked to exit first. A copy installed with M9's scripts is updated too, and M9's certificate is no longer trusted.
- An uninstaller, which asks whether to delete your clips and settings too and removes the Run at startup entry if it starts the uninstalled copy.
- Silent use: `/S` with `/CurrentUser` or `/AllUsers` and `/D=<folder>`; the uninstaller takes `/S` and `/DeleteData`.
- `--exit`: asks the running Clipjump Rust to exit, as from its tray menu, and waits for it.
- About > "Show details" says whether this copy is installed for you, for all users, or not at all.
- `tools\installer\build.ps1` builds both exes and the setup; `tools\sandbox\test-installer.ps1` runs the setup's silent checks in Windows Sandbox.

#### Changed
- A copy installed just for you keeps its settings and clips in `%APPDATA%\clipjump-rs`, as the copy for all users does. The setup marks it with a `clipjump-rs.installed` file next to the exe.
- M9's `tools\uiaccess` scripts are gone: the setup replaces them, and no long-lived signing key is kept in your certificate store any more.

### M9: administrator windows (2026-12-16)

#### Added
- **An installed copy that works in programs running as administrator.** Built with the new `uiaccess` feature, it has UI access, so paste mode, Action Mode keys and Win shortcuts work in elevated windows too, where the portable exe leaves Ctrl+V alone. Windows starts it only signed with a trusted certificate and from Program Files, so it comes with three scripts in `tools\uiaccess`: `build.ps1` (as yourself) makes a local code-signing certificate, builds and signs the exe; `install.ps1` (as administrator) trusts the certificate and installs to `C:\Program Files\Clipjump Rust` with a Start menu entry; `uninstall.ps1` removes it all. The portable exe is unchanged. See "Programs running as administrator" in the README.
- About > "Show details" says whether paste mode works in programs running as administrator.

#### Changed
- The installed copy keeps its settings and clips in `%APPDATA%\clipjump-rs`, never next to the exe.
- The installed copy has File Explorer start the clip editor, the data folder and About's links, so those programs don't get its UI access.
- About's "Show file locations" is now "Show details".

## [0.5.0] - 2026-12-16

Tools: edit a clip in Notepad or Paint, hold a copy without recording it, copy file paths and file contents from File Explorer, an ignore list that can pick a window, and the Channel Organizer to sort channels and clips. Every setting is now in the Settings dialog. Built in milestone M8.

### M8: tools and polish (2026-12-16)

#### Added
- **Edit a clip:** H in paste mode opens the clip in Notepad (`text_editor`), or an image clip in Paint (`image_editor`). Each time you save the file, the clip changes; it keeps its place, fixed mark and tags. Clipjump Rust doesn't wait for the editor to close. Ctrl+H edits in the Channel Organizer, and a text entry in the History window. Clips of copied files can't be edited.
- **Hold clip** (Action Mode B, or the `hold_clip` key): copies what is selected without recording it, and shows it. Ctrl+V pastes it as usual, Insert records it in the active channel, F2 opens Common Formats on it, Esc closes. Alt+C in the History window holds an entry.
- **Copy from File Explorer** (or the desktop): Action Mode C copies the paths of the selected files, X the path of the open folder, and F the contents of the one selected file (an image file as an image, any other as text). Each has a key of its own (`copy_file_path`, `copy_folder_path`, `copy_file_data`).
- **Ignore list window** (Action Mode L, or "Programs to ignore..." in Settings): the programs and window classes whose copies aren't recorded, with "Pick a window" to add the program or class of a window you click. Copies are now also skipped when an ignored window is in front, and Ctrl+V there is a normal paste. New setting `ignore_classes`.
- **Channel Organizer** (Action Mode O, the tray menu, or the `organizer` key): the channels and their clips side by side. Make a channel active, add, rename, delete or reorder channels; preview, paste, edit, reorder, move, copy and delete clips. Right-click menus, and keys such as Alt+Up and Alt+Down.
- **Win shortcuts** (`win_shortcuts`, the "Record only copies made with Win+C and Win+X" checkbox): Win+C and Win+X copy and record; Ctrl+C and Ctrl+X copy without recording.
- **Settings:** `ignore_classes`, `win_shortcuts`, the five new keys under `[hotkeys]`, and `[edit]` with `text_editor` and `image_editor`. The Settings dialog has them all; the ignore list moved to its own window.

- **Formats for Z** (a button in the Settings dialog's Paste mode group): tick the formats Z steps through in paste mode and put them in order. This was `cycle_formats` in the file only.

#### Changed
- Ctrl+H can't be the paste-mode trigger any more: H is a paste-mode key.
- Every setting is now in the Settings dialog, so the tray menu no longer has "Edit settings file" and "Reload settings", and the dialog no longer has an "Edit settings file" button. A hand edit of the file is still picked up a few seconds after you save it.

## [0.4.0] - 2026-12-16

History and search: every copy is kept in a history for 30 days, with a History window to search, preview and paste it again, and F in paste mode searches the clips of every channel. Built in milestone M7.

### M7: history and search-paste mode (2026-12-16)

#### Added
- **History.** Every recorded copy is also added to a history, kept for `keep_days` (30 by default) and then deleted: at startup, every hour, after each copy and when the setting changes. `keep_days = 0` turns the history off and deletes it. Text is kept as plain text, file lists as their paths, and images only with `store_images` (at preview size). Copies to the channel named `pit` are never added.
- **History window** (tray menu History, Action Mode H, or the `history` key): the entries newest first, with when they were copied, their size and the program they came from. Typing in the search box filters the list (every word must match, any case); column headers sort. Space or a middle-click pastes into the window you were in before, and the window closes (`close_after_paste`); Enter or a double-click previews; Ctrl+C copies (recorded as a new copy); Ctrl+E exports to the Documents folder; Del deletes; "Clear all" deletes everything after asking; F5 reloads; right-click has a menu. Several selected text entries paste and copy as one text, a line each. The window is resizable and updates while it is open.
- **Preview window:** the whole text with a Find box (Enter finds the next match, any case), or the picture fitted to the window; Copy puts it on the clipboard.
- **Search-paste mode:** F in paste mode opens a search box where the preview was. It searches the text and tags of every channel, the active channel first, newest first; the preview below the box shows the match with "Match 2 of 5". Up and Down go to older and newer matches, Enter pastes the match (the active channel stays), Ctrl+Enter pastes it and keeps searching, Ctrl+F goes back to paste mode on the match (switching channel), Esc or clicking elsewhere cancels. Paste formats apply as in paste mode.
- **Incognito** in the tray menu: copies are still recorded as clips but not added to the history. The tooltip says "(incognito)". It isn't saved.
- **Settings:** `[history]` with `keep_days`, `store_images` and `close_after_paste`, and `history` under `[hotkeys]`. The Settings dialog has two columns now, with a History group and the History key; it asks before fewer days delete history entries.
- `--list` ends with the number of history entries and their size.

#### Changed
- The database is at version 2 (a `history` table). Version 0.3.0 can't open it once 0.4 has run.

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
