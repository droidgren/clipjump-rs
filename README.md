# Clipjump Rust

A clipboard manager for Windows 10 and 11. Every copy is kept; hold Ctrl and tap V to pick which one to paste.

![Paste mode: the preview by the mouse shows clip 2 of 7 while Ctrl is held](docs/screenshots/paste-mode.png)

It is one small exe with no runtime dependencies. Run it from any folder, or install it with the setup, just for you or for all users. Installed for all users, it also works in programs running as administrator.

Clipjump Rust is a Rust port of [Clipjump](https://github.com/aviaryan/Clipjump) (http://clipjump.sourceforge.net), originally made by Avi Aryan in AutoHotkey. It is unofficial: not affiliated with or endorsed by the original author.

**Website: [droidgren.github.io/clipjump-rs](https://droidgren.github.io/clipjump-rs/)**, with a demo of paste mode you can try in the browser.

**Version 0.11.0.** See [CHANGELOG.md](CHANGELOG.md) for what changed in each version, and [PLAN.md](PLAN.md) for the design and roadmap.

- [Features](#features)
- [Privacy](#privacy)
- [Settings](#settings)
- [Installing](#installing)
- [Running](#running)
- [Programs running as administrator](#programs-running-as-administrator)
- [Building](#building)
- [Code signing policy](#code-signing-policy)
- [License](#license)

## Features

### Recording copies

Every copy is stored in a database, and a short "Transferred to Clipjump Rust {Default}" note appears by the mouse. The tray tooltip shows how many clips there are.

- **Text** keeps its formatting: the HTML and RTF versions that Word, browsers and mail programs offer are stored with it.
- **Images** are stored as PNG. Pasting offers the PNG and a plain bitmap, so Paint and other older programs can paste them too.
- **Files and folders** copied in Explorer are stored as a list of paths. Pasting one of these clips always copies the files, even if they were cut, so an older clip never moves files.
- Text copied together with a picture of it (cells from Excel) is recorded as text only.
- Copying the same thing as the newest clip again doesn't add a second copy. For text, only the words count: copying them again with other formatting updates the newest clip's formatting instead.
- Copies that the source program marks as private are not recorded (see [Privacy](#privacy)).
- **The ignore list:** copies aren't recorded when the program that made them, or the window in front, is on it, and Ctrl+V there pastes as usual. It holds programs (`ignore_apps`) and window classes (`ignore_classes`). Its window (Action Mode L, or "Programs to ignore..." in Settings) can pick a window you click. The original Clipjump (`Clipjump.exe`, `Clipjump_x64.exe`) is on the list from the start, so running both doesn't copy its paste-mode browsing into this history.
- **Win shortcuts** (`win_shortcuts`, off by default, as in the original): Win+C and Win+X copy and record; Ctrl+C and Ctrl+X copy without recording.

### Paste mode

Hold Ctrl and tap V: a preview by the mouse shows the newest clip (its text, a picture of an image, or the names of the files). Release Ctrl to paste the clip shown. A quick Ctrl+V tap pastes as usual.

| Key (Ctrl held) | Action |
|---|---|
| V / C | Older / newer clip (both wrap around) |
| A | Newest clip |
| 1–9 | Jump that many clips (`-` flips the direction) |
| Up / Down | Next / previous channel |
| X | Cycle the release action: Cancel, Delete, Move, Copy (to another channel), Delete all (asks first) |
| Shift on release | Paste the clip, then delete it |
| Z | Change the paste format (see below) |
| Space | Fix the clip at its position: new copies go around it |
| Q | Move the clip to the top |
| T | Tag the clip |
| S | Put the clip on the clipboard without pasting |
| E | Export it to `Documents\Clipjump Rust export N.txt` (`.png` for an image) |
| Enter | Paste and keep paste mode open, to paste several clips in a row |
| H | Edit the clip (see below) |
| J | Join clips (see below) |
| F | Search every channel (see below) |
| F1 | List the keys |

- The next paste mode starts on the clip you pasted last, until you copy something new.
- If the clipboard holds something that wasn't recorded (a password from a password manager, an unusual format), paste mode starts on an extra "Clipboard" entry that pastes it unchanged. Its contents are not shown.
- Ctrl+Shift+V and AltGr+V are left alone. So is Ctrl+V in programs running as administrator, unless Clipjump Rust is installed for all users (see [Programs running as administrator](#programs-running-as-administrator)).

**Paste formats.** Z changes the format the clip is pasted in, and the preview shows the result. By default Z steps through Common Formats, Trim formatting and Sentence case (`cycle_formats`). Common Formats opens a window when you release Ctrl, where you choose any format, see and edit the result, and chain formats. The formats are Trim formatting, Trim white space, Sentence case, lowercase, UPPERCASE, Numbered list, HTML list, BBCode list, DeHTML, UnHTML and Regex replace. They change text clips only, and a formatted paste is plain text. The format lasts until you change it, or goes back to a default after each paste (`default_format`, `revert_format`).

**Editing (H)** opens the clip in Notepad, or an image clip in Paint (`text_editor`, `image_editor`). Each time you save the file the clip changes, keeping its place, fixed mark and tags. Edited text is plain text. Clips of copied files can't be edited.

**Joining (J)** joins the next older clip to the one shown, and J again the one after: the preview shows them one per line, oldest first. Releasing Ctrl pastes them as one text and keeps that text as a new clip; the joined clips stay. Only text clips join. Any key that moves, and X, end the join.

**Searching (F)** searches the clips and tags of every channel. A search box opens where the preview was, and the preview shows the newest match. Every word typed must be in the clip, in any order and case. Up and Down go to older and newer matches, Enter pastes the match, Ctrl+Enter pastes it and keeps searching, Ctrl+F goes back to paste mode on the match, Esc cancels.

### Quick paste

`quick_paste` (off until you choose its keys): hold the keys you chose, such as Ctrl+Alt+Shift, and press 1–9 (or the numpad's) to paste that clip of the active channel at once, without paste mode; 1 is the newest. `quick_paste_channel` can name another channel. The keys reach programs again while Clipjump Rust is disabled. Ctrl+Alt alone can't be chosen: it is AltGr on many keyboards, which types characters such as @ with digits.

### Channels

Channels keep clips apart: copies go to the active channel, and paste mode opens on it. Channel 0 is "Default".

- Each channel can keep at most a number of clips, and clips no older than a number of days. Channel 0's limits are `max_clips` and `max_age_days`; the others' are set in the Channel Organizer.
- A channel whose name starts with `_` is protected: each copy beeps and asks first (Y records it there, N or Esc doesn't, Insert records it in channel 0).

### Action Mode

Ctrl+Shift+A (or the tray menu) opens a menu of one-key commands. Its key works even while Clipjump Rust is disabled.

![Action Mode, in dark mode](docs/screenshots/action-mode.png)

| Key | Action |
|---|---|
| 0–9 | Switch channel (the number after the last makes a new channel) |
| P | PitSwap: to the channel named `pit` and back |
| T | One-time stop: the next copy isn't recorded |
| D | Disable or enable |
| I | Incognito on or off |
| R | Rename the active channel |
| B | Hold clip: copy what is selected without recording it and show it. Ctrl+V pastes it as usual, Insert records it in the active channel, F2 opens Common Formats on it, Esc closes |
| C | Copy the paths of the files selected in File Explorer (or the desktop), a line each |
| X | Copy the path of the open folder |
| F | Copy the contents of the one selected file (an image file as an image, any other file as text) |
| E | Settings |
| H | History window |
| O | Channel Organizer |
| L | Ignore list |
| F2 | List the paste-mode keys |
| Esc | Close |

PitSwap, one-time stop, Disable, Incognito, hold clip, the File Explorer commands and the windows can also have keys of their own (`[hotkeys]`).

### Channel Organizer

Action Mode O, or the tray menu. The channels are on the left, the selected channel's clips on the right in paste-mode order. Add, rename, delete, reorder and activate channels; preview, paste, edit, reorder, move, copy and delete clips. Right-click for menus; the status line lists the keys.

![The Channel Organizer](docs/screenshots/organizer.png)

- **Limits...** (Alt+Enter on a channel) sets how many clips a channel keeps and for how many days; it asks before deleting any.
- **Find** (Ctrl+F) filters the clips as you type: every word must be in the clip's text, tags or program, in any order and case. Esc clears it.
- **New clip** (Ctrl+N) adds a text you type at the top of the channel.
- **Join** (Ctrl+J) adds the selected text clips as one new clip, one per line, oldest first.
- Several clips can be selected (Ctrl+A, Shift or Ctrl and a click); Join and Delete take them all, and Delete asks first.
- **Open in paste mode** (Ctrl+O): the window closes and, with Ctrl still held, paste mode opens on that clip in the program you were in before; releasing Ctrl pastes it. From the menu, the next paste mode starts on it.
- **Properties** (Alt+Enter on a clip): when and where it was copied, its size, and the clipboard formats stored, with their sizes.

### History

Every recorded copy also goes into a history, kept for 30 days (`keep_days`). Copies to the `pit` channel and from sensitive programs are never kept there. Images are kept only with `store_images`.

The History window (tray menu, Action Mode H, or a key of its own) lists the copies newest first, with when they were copied, their size and the program they came from, and filters the list as you type. Column headers sort.

![The History window](docs/screenshots/history.png)

| Key | Action |
|---|---|
| Space, middle-click | Paste into the window you were in before |
| Enter, double-click | Preview (the whole text with a Find box, or the picture) |
| Ctrl+C | Copy |
| Alt+C | Hold |
| Ctrl+H | Edit |
| Ctrl+E | Export |
| Del | Delete |

Selecting several entries and pasting joins their text.

### Tray menu

<img src="docs/screenshots/tray-menu.png" alt="The tray menu" align="right">

Action Mode, History, Channel Organizer, Settings, Open data folder, Run at startup, Incognito, Disable, Clear history, Delete all clips, Maintenance, Check for updates, About and Exit. Items with a key show it.

- **Disable** stops recording and leaves Ctrl+V alone, and the icon turns grey, until you choose it again.
- **Incognito** keeps recording clips but adds nothing to the history, until you choose it again or exit.
- **Clear history...** and **Delete all clips...** (every channel, fixed clips too; the channels stay) say how many first and ask.
- **Check for updates** (also a link in About) asks GitHub for the latest published release and offers to open its page if it is newer. It connects only when you choose it, never at startup or in the background, and sends nothing about you beyond the version in its User-Agent (`clipjump-rs/0.11.0`).

**Maintenance** looks after the database, `data\clipjump-rs.db` (About > "Show details" gives its size):

- **Compact database** rewrites it without free space (SQLite's `VACUUM`) and says how much smaller it got. That also removes what clips deleted before 0.8.0 may have left in the free space.
- **Back up...** saves a copy where you choose (Documents by default) while Clipjump Rust runs: clips, channels, their limits and the history. The settings file isn't in it; copy `clipjump-rs.toml` yourself.
- **Restore...** checks the file you choose (a Clipjump Rust database this version can read, not damaged), says what it holds and asks. Then Clipjump Rust restarts with it in place of your clips, channels and history. The database it had is kept as `data\clipjump-rs.db.before-restore` until the next restore.
- Back up and Restore need SQLite 3.27 or later; where Windows' SQLite is older, they say so.

### Appearance and accessibility

![Paste mode in dark mode](docs/screenshots/paste-mode-dark.png)

- **Dark mode** (`theme`, in Settings > Appearance...): `"system"` follows Windows' light or dark setting for apps (Settings > Personalization > Colors) and changes with it; `"light"` and `"dark"` choose. The preview, the notes by the mouse, paste mode's questions and the search box take light or dark colors. Dialogs get a dark title bar and dark lists; their other parts, menus, message boxes and About stay light, because Windows offers no documented way to darken them. `preview_theme` ("Preview colors") chooses the colors of the preview, the notes and the search box on their own: `"same"` follows `theme`, or `"system"`, `"light"` or `"dark"`. For light title bars with a dark preview, set `theme = "light"` and `preview_theme = "dark"`. Both apply as soon as you save; no restart is needed.
- **The preview** can be larger or smaller (`preview_font_size`), show fewer or more lines of a clip (`preview_lines`), and has a last line with the program a clip was copied in and how long ago, such as "Copied in notepad.exe, 5 minutes ago" (`preview_footer`).
- **Screen readers** (Narrator, NVDA, JAWS) read the preview and the notes by the mouse as they appear, although the focus stays in the program you paste into: the popup raises a UI Automation notification. Windows' UI Automation library is loaded only once a screen reader is running.

## Privacy

Everything stays on your computer. The only connection Clipjump Rust makes is Check for updates, when you choose it.

- **Never recorded:**
  - copies the source program marks as private. Password managers such as KeePass mark passwords this way (`ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, or `CanIncludeInClipboardHistory` = 0). A program that doesn't set these markers can't be told apart from any other. To record such copies too, set `skip_private = false`;
  - copies made in programs on the ignore list;
  - text that matches one of your `never_record` patterns (regular expressions, such as `"^sk-[A-Za-z0-9]{20,}"` for API keys);
  - with `skip_card_numbers`, a copy that is only a payment card number (13 to 19 digits that pass the card checksum, perhaps in groups).

  These don't go into the history either. One-time stop and Disable skip copies too.
- **Deleted after a few minutes:** copies made in a program on the `sensitive_apps` list (for a password manager that doesn't mark its copies) are deleted after `sensitive_minutes` (5) and never kept in the history. So are copies made while the window in front has a title that contains one of the `sensitive_titles`, and, with `sensitive_browser_popups`, copies made in a browser extension's popup. A password manager in the browser, such as Bitwarden's extension, can't mark its copies as private. For it, add `"Bitwarden"` to `sensitive_titles` (for its pop-out window and the web vault) and turn on `sensitive_browser_popups` (for its toolbar popup, which has no title; other extensions' popups count too). Paste mode shows "Deleted in N min" for them. Fixing such a clip keeps it. The Windows clipboard itself is left as it is.
- **Deleted when you say:** limits per channel, `keep_session = false` (channel 0 starts with only its fixed clips), Incognito (nothing is added to the history), `keep_days` for the history, and Clear history and Delete all clips in the tray menu.
- **Wiped:** deleted clips are overwritten with zeros in the database (SQLite's `secure_delete`), and its log is emptied after each delete, so their text doesn't stay in `clipjump-rs.db` or `clipjump-rs.db-wal`. Clips deleted before version 0.8.0 may still be in the file's free space until you compact it (Maintenance > Compact database). Copies of the file made by Windows, a backup program or Maintenance > Back up are beyond reach: a backup holds your clips, so keep it as safe as the data folder.
- **The log** (`--debug`) never holds what you copied or your patterns: only sizes, formats, program names and the number of the pattern a copy matched.

The Settings dialog's **Privacy...** button edits all of these but the ignore list, which has a window of its own.

## Settings

Settings are in `clipjump-rs.toml`, next to the data (see [Where data goes](#where-data-goes)). The first start writes it with a comment explaining every setting. Every setting is also in the Settings dialog (tray menu).

You can edit the file by hand: Clipjump Rust reloads it a few seconds after you save it. If a value is wrong, a note by the mouse names the line and the settings in effect stay. Saving from the dialog keeps your comments.

![The Settings dialog](docs/screenshots/settings.png)

### `[capture]`

| Setting | Default | Meaning |
|---|---|---|
| `max_clips` | `0` | The most clips to keep in channel 0; the oldest are deleted first. 0 = no limit. Fixed clips are never deleted, but they count. Other channels have their own limits (Channel Organizer, Limits...). |
| `max_age_days` | `0` | Delete channel 0's clips older than this many days (not fixed ones). 0 = never. |
| `keep_session` | `true` | Keep channel 0's clips when Clipjump Rust restarts. `false` = it starts with only its fixed clips. |
| `skip_private` | `true` | Never record a copy that its program marks as private, as password managers do. `false` = record such copies too. |
| `store_duplicates` | `false` | Record a copy that is identical to the newest clip. |
| `copy_toast` | `true` | Show "Transferred to Clipjump Rust" after each copy. |
| `copy_beep` | `false` | Play a short tone (1500 Hz, 150 ms, as in the original) after each copy. It plays even when Windows has no sound scheme. |
| `ignore_apps` | the original Clipjump | Programs whose copies are never recorded, by exe name, such as `"KeePass.exe"`: the program that copies, or the one in front. Ctrl+V pastes as usual in them. |
| `ignore_classes` | `[]` | The same for windows of these classes, such as `"Notepad"`. |
| `win_shortcuts` | `false` | Win+C and Win+X copy and record; Ctrl+C and Ctrl+X copy without recording. Win+C and Win+X then no longer reach Windows. |
| `never_record` | `[]` | Text copies that match one of these regular expressions are never recorded, nor kept in the history. Case matters unless a pattern starts with `(?i)`. |
| `skip_card_numbers` | `false` | Never record a copy that is only a payment card number. A number inside other text is recorded. |
| `sensitive_apps` | `[]` | Programs, by exe name, whose copies are deleted after `sensitive_minutes` and never kept in the history. |
| `sensitive_titles` | `[]` | The same for copies made while the window in front has a title that contains one of these texts (case doesn't matter), such as `"Bitwarden"`. |
| `sensitive_browser_popups` | `false` | The same for copies made in an extension's popup in Chrome, Edge, Brave, Vivaldi or Opera, such as Bitwarden's toolbar popup. Other extensions' popups count too. |
| `sensitive_minutes` | `5` | Minutes to keep a copy from a sensitive program, 1–1440. |

### `[paste_mode]`

| Setting | Default | Meaning |
|---|---|---|
| `trigger` | `"Ctrl+V"` | Ctrl and the key that opens paste mode: a letter, a digit, F1–F24 or Insert, but not a paste-mode key (C, X, A, Z, Q, S, E, T, F, H, J, F1, 1–9). With another key, Ctrl+V pastes as usual. |
| `preserve_position` | `true` | Start on the clip pasted last, until something new is copied. |
| `preview_anchor` | `"mouse"` | Where the preview appears: `"mouse"`, `"caret"` (below the text cursor, or by the mouse where there is none) or `"fixed"` (at `preview_x`, `preview_y`, in screen pixels). |
| `preview_delay_ms` | `0` | Milliseconds to wait before showing the preview. |
| `default_format` | `"none"` | The paste format paste mode starts with: `"none"` (paste as copied) or a format name such as `"sentence_case"`. |
| `revert_format` | `false` | Go back to `default_format` after each paste. Otherwise a format chosen with Z lasts until you change it. |
| `cycle_formats` | `["common", "trim_formatting", "sentence_case"]` | The formats Z steps through after "none" ("Formats for Z..." in the Settings dialog). The names: `common`, `trim_formatting`, `trim_whitespace`, `sentence_case`, `lowercase`, `uppercase`, `numbered_list`, `html_list`, `bbcode_list`, `dehtml`, `unhtml`. Regex replace is only in Common Formats, because it needs a search text. |

### `[hotkeys]`

Hotkeys are Ctrl, Alt, Shift or Win (at least one of Ctrl, Alt and Win) and a letter, a digit, F1–F24 or Insert, such as `"Ctrl+Alt+P"`; `""` means none. They can't be Ctrl+C, Ctrl+X or the trigger, nor Win+C or Win+X with `win_shortcuts`. A key that another program has (the original Clipjump has Ctrl+Shift+A) gives a note.

| Setting | Default | Meaning |
|---|---|---|
| `action_mode` | `"Ctrl+Shift+A"` | Open Action Mode in any program. |
| `pitswap` | `""` | PitSwap. |
| `one_time_stop` | `""` | One-time stop. |
| `history` | `""` | Open the History window. |
| `organizer` | `""` | Open the Channel Organizer. |
| `hold_clip` | `""` | Hold clip. |
| `copy_file_path` | `""` | Copy the paths of the files selected in File Explorer. |
| `copy_folder_path` | `""` | Copy the path of the folder open in File Explorer. |
| `copy_file_data` | `""` | Copy the contents of the file selected in File Explorer. |
| `disable` | `""` | Disable Clipjump Rust, or enable it again. |
| `incognito` | `""` | Turn incognito on or off. |
| `quick_paste` | `""` | Modifiers only, such as `"Ctrl+Alt+Shift"` or `"Alt+Shift"`: held with 1–9 they paste that clip at once. They need Ctrl or Alt; not Win (the taskbar's keys) and not Ctrl+Alt alone (AltGr). They can't make a key another hotkey has. |
| `quick_paste_channel` | `"active"` | The channel quick paste takes its clips from: `"active"` or a channel number. |

### `[history]`, `[edit]`, `[startup]`, `[appearance]`

| Setting | Default | Meaning |
|---|---|---|
| `[history]` `keep_days` | `30` | Days to keep each copy in the history. 0 = no history: nothing is added, and what is there is deleted. |
| `store_images` | `false` | Keep copied images in the history too, at preview size (up to 960 × 720). |
| `close_after_paste` | `true` | Close the History window after pasting from it. |
| `[edit]` `text_editor` | `"notepad.exe"` | The program H opens a text clip in: a program name or a full path. |
| `image_editor` | `"mspaint.exe"` | The program H opens an image clip in. |
| `[startup]` `run_at_login` | `false` | Start Clipjump Rust when you log on to Windows (the tray menu's Run at startup). |
| `[appearance]` `theme` | `"system"` | `"system"` (follow Windows' light or dark setting for apps), `"light"` or `"dark"`. |
| `[appearance]` `preview_theme` | `"same"` | The colors of the preview, the notes and the search box: `"same"` (as `theme`), `"system"`, `"light"` or `"dark"`. |
| `preview_font_size` | `0` | The preview's text size in points, 6–36; 0 = Windows' text size. |
| `preview_lines` | `12` | The most lines of a clip's text the preview shows, 1–40 (and at most 250 characters). |
| `preview_footer` | `true` | A last line in the preview: the program the clip was copied in, and how long ago. |

## Installing

There are two ways to use Clipjump Rust:

- **Portable:** put `clipjump-rs.exe` in any folder and run it. Settings and clips are kept next to it.
- **With the setup**, `clipjump-rs-setup-<version>.exe`, which asks how to install:
  - **Just for me** (the default): no administrator rights needed. It installs in `%LOCALAPPDATA%\Programs\Clipjump Rust`, with a Start menu entry. In programs running as administrator, Ctrl+V pastes as usual, without paste mode.
  - **For all users:** Windows asks for an administrator once. It installs in `C:\Program Files\Clipjump Rust`, with a Start menu entry for everyone, and paste mode also works in programs running as administrator (see [below](#programs-running-as-administrator)).

Installed either way, Clipjump Rust keeps each user's settings and clips in `%APPDATA%\clipjump-rs`. The setup starts it when it is done if you leave "Start Clipjump Rust" ticked. Turn on Run at startup in its tray menu to start it at logon.

- **Updates:** run a newer setup. It updates the installed copy, in the same way, without asking again. A running Clipjump Rust is asked to exit first. To change between "just for me" and "for all users", uninstall first.
- **Uninstall** from Settings > Apps (or Control Panel > Programs). It asks whether to delete your clips and settings too (default No); other users' stay either way. It also removes the Run at startup entry if it starts the uninstalled copy.
- **SmartScreen:** the setup isn't signed yet, so Windows may say "Windows protected your PC" for a downloaded copy: choose More info, then Run anyway. Some antivirus programs distrust NSIS setups too.
- **Silent install**, for scripts: `clipjump-rs-setup-<version>.exe /S /CurrentUser` or `/S /AllUsers` (from a prompt running as administrator, or Windows asks). Add `/D=<folder>` (last, without quotes) for another folder; for all users it must be in Program Files. Uninstall with `"<folder>\uninstall.exe" /S`, plus `/DeleteData` to delete the uninstalling user's clips and settings. Exit codes: 0 done, 1 cancelled, 2 failed.
- **Moving from portable:** to keep a portable copy's clips and settings, copy its `clipjump-rs.toml` and `data` folder to `%APPDATA%\clipjump-rs` while neither copy runs.

## Running

Run `clipjump-rs.exe` (or Clipjump Rust from the Start menu). An icon appears in the notification area; right-click it for the menu. Only one instance runs per Windows session; starting it again tells you it is already running.

| Option | Effect |
|---|---|
| `--debug` | Write a log to `data\clipjump-rs.log`. |
| `--data <folder>` | Keep settings and data in `<folder>` instead of the default location. |
| `--list` | Print each channel's limits and clips (their number, date, kind, size, source program, whether they are fixed, when a sensitive one is deleted, and their tags, never their contents) and the number and size of history entries, then exit. Works while the app is running. |
| `--exit` | Ask the running Clipjump Rust to exit, as from its tray menu, and wait up to 5 seconds. Exit code 0 if none was running or it exited, 1 if it is still running. The setup uses it. |
| `--version` | Print the version and the commit it was built from, such as `Clipjump Rust 0.11.0 (abc1234)`, then exit. About > "Show details" shows the same. |
| `--after <pid>` | Wait up to 10 seconds for that process to end, then start. Restore uses it to restart Clipjump Rust. |

`--list` and `--version` print to the console they were started from. Windows doesn't wait for a GUI program, so in cmd use `start /wait clipjump-rs --list`, and in PowerShell pipe it: `.\clipjump-rs --list | Out-Host`.

### Command line

These commands go to the Clipjump Rust that is running, one per call, for scripts, launchers and shortcut keys. `<channel>` is a number or `active`.

| Command | Effect |
|---|---|
| `--paste <channel> <n>` | Paste clip n (1 = the newest) of the channel into the window in front, as quick paste does. Started from a console, that is the console. |
| `--add <text>` | Add the text as a clip at the top of the active channel. `--add -` reads it from the input (UTF-8, at most 32 MB), such as `Get-Content notes.txt \| clipjump-rs --add -`. Copies that `never_record` or `skip_card_numbers` would skip are skipped here too; the text isn't added to the history. |
| `--channel <n>` | Make channel n the active one. The number after the last makes a new channel, as in Action Mode. |
| `--clear <channel>` | Delete the channel's clips that aren't fixed, without asking. |
| `--clear-all <channel>` | Delete all of the channel's clips, fixed ones too, without asking. |

| Exit code | Meaning |
|---|---|
| 0 | Done. |
| 1 | Clipjump Rust isn't running, or can't be reached. |
| 2 | The command is wrong; the usage is printed. |
| 3 | No such channel or clip. |
| 4 | Not now: Clipjump Rust is disabled (`--paste`, `--add`), or paste mode or a question is open. |
| 5 | It failed (the clipboard or the database); the `--debug` log says why. |

Errors are printed to the console, never shown in a window. As for `--list`, use `start /wait` in cmd and `| Out-Host` (or `Start-Process -Wait`) in PowerShell to wait for the exit code. The log records each command and its numbers, never the text added.

Only programs at the running copy's level can send it commands: a sandboxed browser can't. **Installed for all users,** Clipjump Rust has UI access and takes commands only from a program that has it too; otherwise a program running in the background could use it to type into administrator windows. Windows also refuses to start that exe directly from a console (error 740), so start the command through the shell: `Start-Process -Wait "C:\Program Files\Clipjump Rust\clipjump-rs.exe" "--add","text"` in PowerShell, or `start /wait "" "C:\Program Files\Clipjump Rust\clipjump-rs.exe" --add text` in cmd.

### Where data goes

If the exe's folder is writable, or already contains `clipjump-rs.toml`, settings and data are kept next to the exe (portable mode), with clips and history in `data\clipjump-rs.db`. Otherwise they go to `%APPDATA%\clipjump-rs\`, as they always do for a copy installed by the setup (it puts a `clipjump-rs.installed` file next to the exe it installs just for you). About > "Show details" tells you how it was installed and where its data is.

## Programs running as administrator

Windows keeps a program that isn't running as administrator away from the windows of one that is: it hides their keys and drops the keys it sends them. So in such a window (Notepad started with "Run as administrator", an elevated terminal), the portable exe and the copy installed just for you leave Ctrl+V alone, and it pastes as usual, without paste mode.

**Installed for all users, paste mode works there too.** That copy is the same program built with UI access (`uiAccess="true"` in its manifest, the `uiaccess` cargo feature). Windows grants UI access only to an exe in a folder only administrators can change, such as Program Files, and signed with a certificate the computer trusts. The setup doesn't come with such a certificate. Instead, running as administrator, it:

1. makes a new code-signing certificate on this computer, `CN=Clipjump Rust (this computer)` (an end entity that can't act as a certificate authority, valid 50 years);
2. signs the installed exe with it;
3. adds the certificate, without its key, to the computer's trusted root certificates;
4. deletes the certificate and its private key, and checks that Windows accepts the signature.

No key is left that could sign anything else, and no key of the developer's is trusted on your computer. Each update makes a new certificate and removes the older one from the trusted roots; uninstalling removes it. It needs Windows PowerShell, which every Windows 10 and 11 has; where application control limits PowerShell (Constrained Language Mode), the setup says so and installs nothing. **Check first that your organization allows** adding a certificate to the trusted roots.

Running Clipjump Rust itself as administrator would also work, but then it can't start at logon without a prompt, and where Windows asks for a separate administrator account it would run as that account.

- Windows checks the copy for all users each time it starts, so start it from the Start menu, Run at startup, cmd or `Start-Process`; PowerShell's `&` can't start it (it says the operation requires elevation). To list its clips, use the portable exe on its data: `clipjump-rs.exe --list --data %APPDATA%\clipjump-rs`.
- The programs it starts (the clip editor, the data folder, links in About) are started by File Explorer, as from the Start menu, so they don't get its UI access. File Explorer must be running for that.
- **If you used M9's scripts** (`tools\uiaccess`, before the setup): the setup updates that copy in `C:\Program Files\Clipjump Rust` and stops trusting its certificate. That certificate's key is still in your own certificate store; delete it in PowerShell, as yourself: `Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq 'CN=Clipjump Rust local code signing' | Remove-Item -DeleteKey`.

## Building

Requirements: Rust (`x86_64-pc-windows-msvc`; `rust-toolchain.toml` pins 1.100, which rustup installs on first use) and the Visual Studio 2022 Build Tools with the C++ workload and a Windows 11 SDK.

```
cargo build --release
cargo test
cargo test --features bundled-sqlite   # the same tests on compiled-in SQLite
```

The release exe is `target\release\clipjump-rs.exe`. The C runtime is linked statically (`.cargo/config.toml`), so no VC++ redistributable is needed. The exe imports only system DLLs (the allowlist is in `tools\release\check-imports.ps1`). SQLite is Windows' own `winsqlite3.dll`, loaded at runtime from System32.

- **Features:** `bundled-sqlite` compiles SQLite into the exe instead. `uiaccess` builds the copy installed for all users (see [Programs running as administrator](#programs-running-as-administrator)); Windows won't start that exe unless it is signed and in Program Files, so only the setup installs it.
- **Clipboard tests** that overwrite the real clipboard are `#[ignore]`d. Run them with `cargo test -- --ignored --test-threads=1 clipboard`. They save and restore the clipboard text, but anything else recording the clipboard (Windows clipboard history, another clipboard manager) will see the test strings.
- **The setup** needs NSIS (`winget install NSIS.NSIS`). `powershell -ExecutionPolicy Bypass -File tools\installer\build.ps1` builds both exes (the `uiaccess` one in its own target folder in `%TEMP%`, leaving `target\release` alone) and writes `target\installer\clipjump-rs-setup-<version>.exe`; `-SkipBuild` reuses the built exes. The setup script is `tools\installer\clipjump-rs.nsi`, and `tools\installer\sign.ps1` is the part that signs on install. `tools\sandbox\test-installer.ps1 -Prepare <folder on C:>` sets up a Windows Sandbox run of its silent install and uninstall checks.
- **The icon** is drawn by `tools\make-icon.ps1` (System.Drawing); rerun it to regenerate `res\clipjump-rs.ico`.
- **Manual checks** per milestone are in [docs/manual-tests.md](docs/manual-tests.md).

### CI and releases

GitHub Actions checks every push to `main` and every pull request (`.github/workflows/ci.yml`): `cargo fmt --check`, clippy with warnings as errors on the default, `bundled-sqlite` and `uiaccess` builds, the tests with and without bundled SQLite, the setup build, `tools\release\check-imports.ps1`, and the sizes in the run's summary. The exes and the setup are kept 14 days as the run's artifacts.

To release:

1. `powershell -ExecutionPolicy Bypass -File tools\release\bump.ps1 X.Y.Z` sets the version in `Cargo.toml` and `Cargo.lock` and dates the CHANGELOG's Unreleased section. Commit, then tag `vX.Y.Z` and push the tag.
2. `.github/workflows/release.yml` checks the tag against them (`tools\release\check.ps1`, which also runs locally), builds and tests again, packs `clipjump-rs-X.Y.Z-portable.zip` (the exe, LICENSE, NOTICE, README and CHANGELOG), `clipjump-rs-setup-X.Y.Z.exe` and `SHA256SUMS.txt` (`tools\release\package.ps1`), and makes a **draft** GitHub Release with the CHANGELOG section as its notes.
3. Check the downloaded files (`Get-FileHash` against `SHA256SUMS.txt`, the setup in Windows Sandbox), then publish the draft by hand. Releases are not code-signed yet, so Windows SmartScreen warns about the setup.

Run the release workflow by hand with `dry_run` to build the files without a tag or a release.

**Signing** is built into the release workflow but off until the repository has the Actions variable `SIGNPATH_ORGANIZATION_ID` and the secret `SIGNPATH_API_TOKEN`. SignPath then signs the exe, the setup is made again with the signed exe in it, SignPath signs the setup, and `tools\release\check-signatures.ps1` checks both. For a release, approve both requests at SignPath, each within 2 hours; a dry run uses the test certificate. The SignPath project is `clipjump-rs`, with the signing policies `release-signing` and `test-signing` and the artifact configurations `exe` and `setup` (`tools\release\signpath`).

## Code signing policy

Releases aren't signed yet. This is the policy planned for when they are, if SignPath Foundation accepts the project:

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- **What is signed:** the portable `clipjump-rs.exe` and the setup, built by GitHub Actions from this repository's source. The copy installed for all users is signed on your own computer instead (see [Programs running as administrator](#programs-running-as-administrator)).
- **Roles:** [droidgren](https://github.com/droidgren) is the author, reviews changes from others, and approves each signing request by hand.
- **Privacy:** this program will not transfer any information to other networked systems unless specifically requested by the user. The only connection it makes is Check for updates, when you choose it (see [Privacy](#privacy)).

## License

Apache License 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). Clipjump Rust is a clean-room reimplementation and contains no code, text or assets from Clipjump or Clipjump-plus.
