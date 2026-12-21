# Clipjump Rust — Plan

Status: plan approved 2026-12-14 (decisions in §10). M0 (toolchain and skeleton) done 2026-12-14. M1 (capture text and persist) built 2026-12-14. M2 (paste mode, text) built 2026-12-15; its release exe passed the Windows Sandbox check (M0 #13), and the M2 manual checks were run, which led to one fix (an OLE-emptied clipboard counts as empty). Paste mode in administrator windows moved to M9 (decision 13). M3 (images, files, rich text) built 2026-12-15; its clipboard tests and a scripted capture run passed in Windows Sandbox. The manual checks are in progress: tests 10 and 11 (Word formatting) led to changes in decision 14 and are to be rerun. M4 (settings and tray) built 2026-12-15; the settings choices are decision 15. Its manual checks passed 2026-12-15 after one fix (`copy_beep` plays the original's tone, which needs no Windows sound scheme), and the version became 0.1.0. M5 (paste formats and the rest of paste mode) built 2026-12-15; the choices made while building it are decision 16. Its manual checks passed 2026-12-16, and the version became 0.2.0. M6 (channels, Action Mode, PitSwap and one-time stop) built 2026-12-16; the choices made while building it are decision 17. Its manual checks passed 2026-12-16, and the version became 0.3.0. M7 (history, History window, search-paste mode) built 2026-12-16; the choices made while building it are decision 18. Its manual checks passed 2026-12-16, and the version became 0.4.0. M8 (edit clip, hold clip, copying paths and file contents from File Explorer, the ignore-list window, the Channel Organizer and Win shortcuts) built 2026-12-16; the choices made while building it are decision 19. Its manual checks passed 2026-12-16, and the version became 0.5.0. M9 (administrator windows: an installed variant with UI access, signed on this computer) built 2026-12-16; the choices made while building it are decision 20. The exe was built and signed and Windows refuses it outside Program Files as it should. M10 (an installer, for one user or, as administrator, for all users with the M9 variant) planned 2026-12-16 and built 2026-12-17; the choices made while building it are decision 21. It replaces M9's install scripts, so M9's remaining manual checks were run with M10's. Its silent install, update and uninstall checks pass in Windows Sandbox. The manual checks passed 2026-12-17 (the setup has to be started from a drive SYSTEM can read; the developer's D: isn't, see decision 21), and the version became 0.6.0, which covers both M9 and M10 (§3 had planned them as v0.6 and v0.7). M11–M14 are planned in PLAN-M11-M14.md (2026-12-18). M11 (the release pipeline: CI, draft releases from tags, the build's commit in About and `--version`, About's authorship, a Check for updates that runs only when chosen, and `src/app.rs` split into `src/app/`) built 2026-12-18; the choices made while building it are decision 22. Its local checks pass (format, clippy on three feature sets, tests, imports, the update check in Windows Sandbox), and the version became 0.7.0. On GitHub (2026-12-18) the pull request's CI run passed, the tag v0.7.0 made a draft release whose files match `SHA256SUMS.txt`, and 0.7.0 was published as the first public release; Check for updates then offers it to an older version. On the developer's managed PC, a Defender attack-surface-reduction rule (ransomware protection) refuses to start the freshly downloaded, unsigned exe until it is better known, one more reason for code signing (§7). M12 (privacy and retention: limits for every channel, `keep_session`, copies never to record and card numbers, sensitive programs, keys for Disable and Incognito, Clear history and Delete all clips in the tray, secure delete) planned and built 2026-12-18; the choices made while building it are decision 23. Its local checks pass (format, clippy on three feature sets, tests, imports, a scripted run in Windows Sandbox of never_record, card numbers, `keep_session`, a sensitive program's expiry and the wiped database file), and the version became 0.8.0. Its manual checks (`docs/manual-tests.md`) are to be run. M13 (power-user paste: quick paste with a key and a digit, commands for the running copy from the command line, joining clips in paste mode and the Organizer, and the Organizer's Find, New clip, Open in paste mode, Properties and multi-select) planned and built 2026-12-18; the choices made while building it are decision 24. Its local checks pass (format, clippy on three feature sets, tests, imports, the commands other than `--paste` against a running debug copy), and the version became 0.9.0. Its manual checks (`docs/manual-tests.md`) are to be run. M14 (polish and accessibility: dark mode, screen-reader announcements of the popup, the preview's size, lines and footer, and Maintenance in the tray: Compact, Back up and Restore) planned and built 2026-12-18; the choices made while building it are decision 25. Its local checks pass (format, clippy on three feature sets, tests, imports, a restore swapped in at start by a debug copy after `--after` waited), and the version became 0.10.0, not 1.0.0, since the manual checks of M12–M14 are still to be run. A scripted run of M14's manual checks in Windows Sandbox (2026-12-18) passed what can be driven without a real keyboard (`docs/manual-tests.md`) and found two bugs, fixed in 0.10.1: the setup's first install for all users on a computer failed while signing (decision 21), and three tray menu items shared their underlined letters. 0.10.1 also adds `skip_private` to the Privacy dialog, so that respecting the private markers (on since M1) can be turned off. 0.11.0 (2026-12-21) adds `sensitive_titles` and `sensitive_browser_popups`, for password managers in the browser such as Bitwarden's extension, which can't mark their copies as private, and `preview_theme`, the popups' colors apart from the dialogs' (decision 26).

**Sources read**
- `aviaryan/Clipjump` at `6777987` (2016-04-22, v12.5). This is the original. Paths below without a prefix refer to this repo.
- `telppa/Clipjump-plus` at `d41f39a` (2024-02-11, v12.6). Paths for this repo are prefixed `plus:`.
- The installed reference at `D:\Tools\Clipjump_12.5_x64\`. Its `Clipjump.ahk` is byte-identical to the original repo's HEAD.

I read only the structure of clip data: file names, sizes, clipboard-format IDs and the DB schema. No clip contents were opened or copied.

---

## 0. Licensing and attribution

| Repo | License | Notes |
|---|---|---|
| aviaryan/Clipjump | Apache-2.0 | Stated in `NOTICE.txt` and in the header of `Clipjump.ahk`. There is no `LICENSE` file, so GitHub shows "no license". `NOTICE.txt` asks that it "remains intact" on redistribution. |
| telppa/Clipjump-plus | No license of its own | Derived from Apache-2.0 code. telppa's own additions (for example `plus:lib/BTT.ahk`, the new Chinese translation and the bug fixes) carry no grant, so treat them as all rights reserved. |

**What a clean-room port owes legally.** Behavior and ideas are not copyrightable, so if we copy no code, text or assets, Apache-2.0 places no obligations on our code. We will still credit the original as a courtesy and because the README must.

**We reuse no files** from either repo: no translations, icons or help text, and nothing from Clipjump-plus. If that ever changes for an Apache-2.0 file from the original, we keep its copyright line ("Copyright (C) 2013 Avi Aryan"), include its `NOTICE.txt` text in our `NOTICE` and mark the files we changed.

**Plan** (decided)
- License clipjump-rs under Apache-2.0.
- Draw a new icon, so it isn't mistaken for the original.
- English only. No translation files.
- Add a `NOTICE` that reads: "Clipjump Rust is by droidgren (https://github.com/droidgren, https://github.com/droidgren/clipjump-rs). It is a Rust port of Clipjump, originally made by Avi Aryan in AutoHotkey (https://github.com/aviaryan/Clipjump, http://clipjump.sourceforge.net). It is unofficial: not affiliated with or endorsed by the original author." (Since M11, decision 22. Until then it read: "Clipjump Rust is an unofficial Rust port of Clipjump by Avi Aryan (…). Not affiliated with or endorsed by the original author.")
- The README opens with the same facts and links.
- About credits droidgren and says Clipjump was "Originally made by Avi Aryan in AutoHotkey", with the original's links, but without the "not affiliated" sentence, which stays in the README and NOTICE (since M11).
- Apache-2.0 §6 grants no trademark rights. The "-rs" suffix plus the "unofficial" wording keeps the name honest.

---

## 1. Feature inventory

Hotkeys are the defaults from `save_Default()` (`lib/Settings GUI Plug.ahk:394`). "PM" means paste mode.

### 1.1 Clipboard capture (`Clipjump.ahk:401-542`, `762-849`)

**Trigger and capture.** Clipjump uses AHK's `OnClipboardChange` and stores all formats as one AHK `ClipboardAll` blob per clip (a `.avc` file).

**Changes that are skipped:**
- Changes less than 200 ms after the previous change are dropped as "machine-made". Note that this drops the second event, not the first.
- When `monitorClipboard=0`, only copies made with Ctrl+C or Ctrl+X are recorded. The `nativeCopy`/`nativeCut` hotkeys set a flag that lasts 1 s (`Clipjump.ahk:638-683`).
- Copies made while a window in `ignoreWindows` (a `|`-separated list of window classes) is active.

**Duplicates.** A clip identical to the last one is skipped if both its text and its format list match. However, `is_duplicate_copied=1` (the default) clears the last-clip memory on a manual Ctrl+C, so manual duplicates are stored.

**Clip kinds.**
- Text (`A_EventInfo=1`).
- Non-text (`=2`, such as images). For these a JPEG thumbnail is written to `cache\thumbs\N.jpg` with quality `Quality_of_Thumbnail_Previews=90`.

**After a capture:**
- A tooltip "Transferred to Clipjump {Channel}" shows for 500 ms (`Show_Copy_Message=1`).
- An optional beep (`CopyBeep=0`, `beepFrequency=1500`).
- A history entry is added unless incognito is on or the channel is named `pit`. Images are only added to history if `Store_Images=1`.

**Other capture rules:**
- **Cut = delete:** after a cut in `cut_equalto_delete` windows (`XLMAIN QWidget`: Excel, Kingsoft), Clipjump also sends Del.
- **Excel hacks:** it avoids opening the clipboard while Excel is active and uses a "fool GUI" to steal focus (`Clipjump.ahk:434-453`, `775-781`).
- **Protected channels** (name starts with `_`): before each capture it beeps and asks Y / N / Insert, where Insert sends the clip to channel 0 instead (`Clipjump.ahk:785-804`, `website/docs/channels.html`).
- **Size limit, channel 0 only:** when the count reaches `Minimum_No_Of_Clips_to_be_Active (20) + Threshold (10)`, the oldest `Threshold` clips are deleted (`compacter`, `Clipjump.ahk:1146`). Other channels are unlimited (`lib/multi.ahk:94`).
- **Keep_Session=0** empties channel 0 at startup (`validate_Settings`).
- At startup Clipjump sets the system clipboard to empty (`Clipjump.ahk:95`).

### 1.2 Paste mode (Ctrl+V): the core state machine

Sources: `Clipjump.ahk` `paste:` 320-399, `moveBack:` 544, `cancel:`…`deleteall:` 605-636, `ctrlCheck:` 881-1001, `hkZ_pasteMode` 1046, `PasteModeTooltip` 858, `showPreview` 1227. Key list: `languages/english.txt` `TIP_help` and `website/docs/shortcuts.html`.

**Model.** Clips in a channel are numbered by file, 1..N, where N is the newest. The UI shows "Clip k of N" with k=1 for the newest. The cursor is `TEMPSAVE`.

**Entering paste mode.** Ctrl+V is registered as the `$^V` hotkey with exactly Ctrl held. Alt, Shift and AltGr do not trigger it.
- If the active window is in the ignore list, Clipjump sends a native Ctrl+V and stops.
- It saves the current clipboard (`oldclip_data := ClipboardAll`).
- If the channel is empty, it shows "{Default} Clip 0 of 0 / Clipjump is empty / Release Ctrl to exit". Only Up and Down (switch channel) work.
- Otherwise it loads clip `TEMPSAVE` onto the system clipboard and shows a tooltip near the mouse, or at `pstMode_X/Y` if set. The tooltip contains:
  - `{Channel} Clip k of N`
  - the type, `[Text]` or `[File/Folder]`
  - the paste format, `[fmt]`
  - the tags, `(tags)`
  - `[FIXED]` if the clip is pinned
  - the first 200 characters, followed by `[More]` if longer
- Image clips get a borderless topmost picture window instead. It shows the thumbnail, halved if larger than half the screen, placed below the mouse.
- After showing a clip the cursor moves one older, wrapping from the oldest back to the newest. Each further V press repeats this.
- `IScurCBACTIVE`: if the newest clip is still the live clipboard, the first V press does not reload it from file.

**Start position** (`ini_PreserveClipPos=1`, the default). After a paste, the cursor stays on the pasted clip, so the next Ctrl+V starts there. A new capture resets the cursor to the newest clip. With the setting off, paste mode always starts at the newest clip.

**Keys while Ctrl is held** (all customizable in `ClipjumpCustom.ini` through `pastemodekey.*`):

| Key | Action | Source |
|---|---|---|
| V | Next (one older), with wrap-around | `paste:` |
| C | Previous (one newer), with wrap-around | `moveBack:` |
| X | Cycle the sub-mode: Cancel → Delete → Move → Copy → Delete All → Cancel. Entering Cancel **disables all other PM keys**, leaving only X active. | `cancel:` 605 |
| Z | Cycle the paste format (pformat plugins). The preview is re-rendered if the format is "previewable". | `Formatting:` 685 |
| Space | Toggle "fixed" (pin the clip at its position) | `fixate:` 715 |
| S | End paste mode and put the clip on the system clipboard ("System clipboard has clip N") | `Ssuspnd:` 1026 |
| E | End paste mode and export the clip to `My Documents\exportN.cj` (raw ClipboardAll) | `export:` 1468 |
| Up / Down | Channel +1 / −1, with wrap-around. Each channel remembers its own cursor. | `channel_up:` 1071 |
| A | Jump to the newest clip | `navigate_to_first:` 746 |
| Q | Move the current clip to position 1, then jump there | `move_to_first:` 741 |
| 1..9 | Jump n clips ahead. `-` toggles the direction. | `AddjumpClip:` 728 |
| F | Search-paste mode (§1.3) | `lib/searchPasteMode.ahk` |
| H | Edit the clip in `default_editor` (Notepad), or in `default_image_editor` (mspaint) for images. Clipjump waits for the editor to exit; Esc cancels. | `editClip()` 1483 |
| T | Tag prompt with space-separated tags. Ends paste mode. | `setClipTag:` 753 |
| Enter | Multi-paste: paste now and stay in PM. Releasing Ctrl afterwards *cancels* instead of pasting again. | `multiPaste:` 588, 889 |
| Shift (held at release) | "Pop": paste, then delete the clip | 936, 967 |
| F1 | Help tooltip listing the keys | `pstMode_Help:` 1031 |

**On Ctrl release** (polled every 50 ms by `ctrlCheck`), the action depends on the sub-mode:
- **paste:**
  - Apply the paste format, if any, to the clipboard.
  - Send `^{vk56}` (Ctrl+V). If `Show_pasting_tip=1`, show "Pasting…".
  - If Shift was held, delete the clip (pop).
- **cancel:** show "Cancelled" and restore the original clipboard.
- **delete:** delete the clip, renumber the rest and restore the original clipboard.
- **move / copy:** show a modal "choose channel" listbox, then move or copy the clip (`API.manageClip`).
- **delete all:** show a Y/N console tooltip and empty the channel if confirmed.
- **After every action:**
  - Reset the cursor, unless `PreserveClipPos` is set.
  - Revert to the default paste format if `revFormat2def=1`.
  - Save the per-channel `prefs.ini`.

**Fixed clips** (`manageFIXATE`, 820). When a new clip is added, every fixed clip is swapped one slot older. This keeps its *position counted from the newest* unchanged.

**Variants**
- `WinForPasteMode=1`: the hold key is LWin instead of Ctrl, so the trigger is Win+V (`lib/settingsHelper.ahk`).
- `winClipjump=1`:
  - Ctrl+C and Ctrl+X bypass Clipjump: monitoring is blocked while they run.
  - Win+C and Win+X copy into Clipjump (`copyCutShortcuts`, 1433).
- `startSearch=1`: paste mode opens directly in search mode.

### 1.3 Search-paste mode (`lib/searchPasteMode.ahk`)

- **Opening it.** F in PM opens a one-line edit box above the tooltip, with an "n/m" match counter beside it.
- **Search.** It searches clip text and tags across **all channels**. Search terms are space-separated and all must match (AND, case-insensitive). The preview jumps to the match, switching channel if needed.
- **Keys:**
  - Up / Down: next / previous result.
  - Enter: paste.
  - Home or Esc: cancel.
  - Ctrl+F: back to plain PM.
  - Ctrl+Enter: multi-paste without leaving the search.
  - Releasing Ctrl does **not** end search mode.

### 1.4 Channels (`lib/multi.ahk`, `website/docs/channels.html`)

- Channel IDs are 0..n with names in `settings.ini [Channels]`. Channel 0 is "Default", and it alone is size-limited and affected by `Keep_Session`.
- **Switching channel** works three ways:
  - Up/Down in PM.
  - The number keys 0-9 in Action Mode.
  - The Channel Organizer.
- **Special names:**
  - A name starting with `_` makes a protected channel (§1.1).
  - A channel named `pit` is never written to history.
- **PitSwap** toggles between the current channel and the `pit` channel. Its hotkey `pitswap_K` is unset by default; Action Mode uses P.
- **Channel Organizer** (`lib/channelOrganizer.ahk`) has a channel listbox and a clip list.
  - **Channel operations:** new, rename (F2), delete, move up/down, set active.
  - **Clip operations:** preview (Enter), paste (Space), properties (Alt+Enter), open in paste mode (Ctrl+O), edit (Ctrl+H), move up/down (Alt+Up/Down), move (Alt+X), copy (Alt+C), delete (Del), new clip (Ctrl+N).
  - **Other:** search (Ctrl+F), refresh (F5), new channel (Ctrl+Shift+N).

### 1.5 Action Mode (Ctrl+Shift+A) (`Clipjump.ahk:1282-1331`)

A key-driven menu drawn as a tooltip (`TT_Console`). Each entry is one key:

| Key | Action | Key | Action |
|---|---|---|---|
| 0-9 | Switch to that channel | M | Plugin manager |
| H | History tool | O | Channel organizer |
| C | Copy file path(s) | P | PitSwap |
| X | Copy active folder path | T | One-time stop |
| F | Copy file data | E | Settings |
| D | Disable/enable Clipjump | L | Ignore-windows manager |
| B | Hold clip | U | Sync Clipjump clipboard |
| F1 | Help | F2 | PM shortcuts help |
| Esc | Close the menu | | |

What these actions do:
- **Copy file path(s):** the Explorer selection, through `Shell.Application`. In other windows it sends Ctrl+C.
- **Copy active folder path:** the path of the Explorer window, or the Desktop. In other windows it sends Alt+D, Ctrl+C.
- **Copy file data** (`CopyFileData:` 1351):
  - an image file becomes an image clip;
  - a `.cj` or `.avc` file is loaded as a clip (not carried over to clipjump-rs);
  - any other file becomes its text contents.
- **Disable:** turns off capture, the PM hotkey and the copy/cut hotkeys, and switches to the grey tray icon.
- **One-time stop:** ignores the next clipboard change.
- **Hold clip** (`holdClip:` 1098): copies the selection *without* recording it and shows it in a popup.
  - While the popup is open, Ctrl+V pastes natively.
  - Insert records the clip.
  - F2 runs the Common Formats chooser.
  - Esc discards.
- **Sync Clipjump clipboard:** re-sets the clipboard to its own contents so the change is captured.

### 1.6 History tool (`lib/History GUI Plug.ahk`)

- **Storage.** SQLite `cache\data.db` (schema in §2). Every text capture is added; images only when `Store_Images=1`.
- **Retention.** Entries older than `Days_to_store=30` are deleted at startup. Setting `Days_to_store=0` turns history off entirely (it sets incognito, see `validate_Settings`).
- **Window** (hotkey `history_k`, unset by default; Action Mode H):
  - ListView with Clip | Date | Size columns.
  - Search box with a "partial" checkbox.
  - Buttons: Preview, Delete, Clear all.
- **Shortcuts:**
  - Ctrl+C: copy.
  - Space or middle-click: insta-paste. The window closes afterwards if `HisCloseOnInstaPaste=1`.
  - Alt+C: hold clip.
  - Ctrl+H: edit.
  - Ctrl+E: export.
  - Del: delete.
  - F5: refresh.
  - Ctrl+F: search.
- **Preview window.** A text view with a find box, or an image view.

### 1.7 Paste formats (pformat plugins, `plugins/pformat.*`)

- **Common Formats** opens a chooser at paste time. Its formats: None, HTMLList, BBCodeList, TrimFormatting, NumberedList, lowercase, UPPERCASE, TrimWhiteSpace, DeHTML, UnHTML, RegexReplace (with two input lines, needle and replacement). Users can add their own in `user.ahk`.
- **Trim Formatting** (`pformat.noformatting`) keeps plain text only and strips trailing CR/LF.
- **SentenceCase.**
- **Settings:** `default_pformat` and `revFormat2def`.

### 1.8 Tray menu and icons (`lib/aboutGUI.ahk:79`)

**Menu items:**
- About (the default item).
- Action Mode.
- Maintenance:
  - Delete [File/Folder] clips (a plugin);
  - Check for updates (SourceForge `version.txt`).
- Options:
  - Incognito (no history);
  - Disable Clipjump;
  - Run at startup (a `Startup\Clipjump.lnk` shortcut, refreshed with the current path at each start, which keeps it portable).
- Tools: Organizer, History, Ignore-windows manager, Plugin manager, Settings.
- Help: PM shortcuts, FAQ, CHM.
- Reload customizer, Restart, Exit.

**Tooltip** reads `Clipjump {Channel}`.

**Icons:** normal, `no_history.ico` (incognito) and `no_monitoring.ico` (disabled or one-time stop).

### 1.9 Settings GUI (`lib/Settings GUI Plug.ahk`)

- **Main:** limit max clips, max clips (20), threshold (10), thumbnail quality (90), start PM in search, revert format, copy beep, copy message, keep session, preserve clip position, Win-based copy/cut, default pformat.
- **History:** days to store (30), store images (0).
- **Shortcuts:** paste key letter (V), Action Mode, History, Organizer, copy file path, copy folder path, copy file data, hold clip, plugin manager, PitSwap.
- **Other:**
  - an "Advanced" link that opens `settings.ini` in Notepad;
  - a link to the ignore-windows manager.
- INI-only keys are listed in §2.

### 1.10 Extensibility (I'd drop most of this, see §3)

- **`ClipjumpCustom.ini`** (`lib/customizer.ahk`, `website/docs/custom.html`). Each section is a mini-script:
  - commands: `bind=<hotkey>`, `run=<label|func()>`, `tip=`, `send=` (AHK send syntax), `sleep=`, `noautorun=`;
  - `var=value` sets internal variables, which is also how PM keys are remapped.
  - Sections without a `bind` auto-run at startup. "Reload customizer" is in the tray menu.
- **Plugins** (`lib/pluginManager.ahk`): AHK files compiled into the script through `plugins/_registry.ahk`, with `;@Plugin-*` metadata headers. The bundled plugins:
  - hotPaste (hotstrings that paste a given clip);
  - noformatting_paste;
  - deleteFileFolder;
  - updateClipjumpClipboard;
  - `external.*` tools: ignore-windows manager, INI editor, translation cleaner, history path cleaner.
- **Public API** (`lib/API.ahk`, `publicAPI.ahk`, `ClipjumpCommunicator.ahk`). Other AHK scripts call it through `WM_COPYDATA` with `API:` strings. Functions include `paste(ch, clip)`, `getClipAt`, `addClip`, `deleteClip`, `manageClip`, `emptyChannel`, `pasteText`, `IncognitoMode`, `disable` and `blockMonitoring`. The reply goes back through `%TEMP%\clipjumpcom.txt`.

### 1.11 Other features

- **Languages:** 7 language files (§2). Dropped: clipjump-rs is English only.
- **Portable by design:** `SetWorkingDir %A_ScriptDir%`, so everything is relative to the exe.
- **CHM help.**
- **Process priority** setting (`[System] Priority`).
- **`RAM_Flush`** calls `EmptyWorkingSet`.

### 1.12 What Clipjump-plus changes (`plus:Readme.md`)

- Version 12.6, x64 only.
- All tooltips go through BTT, its own tooltip library.
- Fixes:
  - History GUI control positions and highlighting;
  - the image-preview position in PM, plus `-DPIScale`;
  - a copy failure in Excel (it waits for `A_EventInfo`).
- New Chinese translation and aligned Action Mode text.

It adds no new user-facing features. Its fixes point at real pain spots: DPI, Excel and tooltip glitches.

---

## 2. Reference install (`D:\Tools\Clipjump_12.5_x64\`)

```
Clipjump_x64.exe     481 KB  compiled AHK v1 x64, v12.5
Clipjump.ahk                 source, identical to the original repo HEAD
Clipjump_x64.ahk             2-line launcher (#NoTrayIcon; run Clipjump.ahk)
Clipjump.chm                 help
ClipjumpCustom.ini           customizer (1 section: Ctrl+Alt+Shift+F12 -> disable_clipjump)
publicAPI.ahk                API include for other AHK scripts
settings.ini                 configuration (UTF-16LE with BOM)
sqlite3.dll        1.6 MB    byte-identical to Clipjump-plus's copy (the original ships a 418 KB one)
icons/                       no_history.Ico, no_monitoring.ico, octicons-local.ttf (icon font for Organizer buttons)
languages/                   english, german, swedish, Nederlands, PortugueseBR, Russian, 简体中文 (.txt)
lib/                         18 .ahk + SQLiteDB/Class_SQLiteDB.ahk
plugins/                     11 .ahk + _registry.ahk + pformat.commonformats.lib/{unhtml,user}.ahk
cache/
  clips/      channel 0:  12 *.avc
  clips1/     channel 1: 490 *.avc (137 MB) + prefs.ini
  thumbs/, thumbs1/       JPEG thumbnails <n>.jpg for image clips (80 files, 4 MB)
  history/    empty (holds history images when Store_Images=1)
  data.db     4 MB, history table with 1424 rows
  edit.txt, prev.html     temp files for edit (H) and the history preview
```

Ten files in `lib/`, `plugins/` and `languages/` differ from the repo. These are local edits or a different build, and the main script is unchanged.

Clipjump_x64.exe is **currently running** (PID 29684). I have not touched it.

**settings.ini**
- **Encoding:** INI in UTF-16LE with a BOM, read and written with AHK `IniRead`/`IniWrite`.
- **Sections and keys:**
  - `[Main]`: limit_MaxClips, Minimum_No_Of_Clips_to_be_Active, Threshold, Show_Copy_Message, Quality_of_Thumbnail_Previews, Keep_Session, CopyBeep, default_pformat, ini_PreserveClipPos, startSearch, revFormat2def, winClipjump, monitorClipboard.
  - `[Clipboard_History]`: Days_to_store, Store_Images.
  - `[System]`: Version, Priority, default_editor, default_image_editor, RAM_Flush, and optionally lang.
  - `[Shortcuts]`: Copyfilepath_K, Copyfolderpath_K, Copyfiledata_K, onetime_k, paste_k (a single letter), actionmode_k, pluginManager_K, holdClip_K, chOrg_K, history_k.
  - `[Channels]`: pitswap_K plus `<id>=<name>` lines.
  - `[Advanced]`: instapaste_write_clipboard, Show_pasting_tip, windows_copy_shortcut, windows_cut_shortcut, is_duplicate_copied, beepFrequency, ignoreWindows, cut_equalto_delete, pstMode_X/Y, HisCloseOnInstaPaste, WinForPasteMode.
  - `[Clipboard_history_window]` and `[Organizer]`: window geometry.
- **Hotkey syntax.** Hotkeys use AHK modifier symbols (`^` Ctrl, `+` Shift, `!` Alt, `#` Win), for example `+^a`. The customizer `bind=` uses the readable form `Ctrl+Alt+Shift+F12`, parsed by `lib/HotkeyParser.ahk`.

clipjump-rs does not read this file. Its own settings file is a separate design (§6).

**ClipjumpCustom.ini.** A UTF-8 INI where each section is a script (§1.10).

**Language files** (`lib/translations.ahk`): plain-text `KEY = value` files with about 340 keys, English as the fallback. Not used by clipjump-rs.

**Clip storage**
- **Layout:** one folder per channel, `cache\clips<id>` (no suffix for channel 0). File `<n>.avc` is clip n, where a higher n is newer, numbered 1..N with no gaps. Thumbnails live in the matching `cache\thumbs<id>\<n>.jpg`.
- **`prefs.ini` per channel:** UTF-8 INI with sections `[<n>]` and keys `fixed = 1` and `Tags = a b c`.
- **`.avc` format** (AHK v1 `ClipboardAll`), which I verified from headers on 502 files:

  ```
  repeat { u32 format_id; u64 size  (u32 on 32-bit builds); u8 data[size] }
  u32 0                       terminator; 271 of the 490 files in clips1 have 1 extra trailing byte
  ```

  Fixed IDs that occur: 13 CF_UNICODETEXT, 16 CF_LOCALE, 8 CF_DIB, 15 CF_HDROP.

  **Registered formats** (IDs ≥ 0xC000, such as HTML or RTF) are stored **by number only**. Those numbers are assigned per Windows session. The channel 0 and channel 1 folders show different IDs for what are clearly the same formats, so the format names are lost.

**History DB** (`cache\data.db`: page size 1024, journal=delete, user_version 0)

```sql
CREATE TABLE history (
  id     INTEGER PRIMARY KEY AUTOINCREMENT,
  data   TEXT,     -- clip text, or "[IMAGE]"
  type   INTEGER,  -- 0 text, 1 image
  fileid TEXT,     -- image only: relative path cache\history\<15 random chars>.jpg
  time   TEXT,     -- local time 'YYYY-MM-DD HH:MM:SS'
  size   INTEGER   -- strlen+3 for text; file bytes for images
);  -- plus sqlite_sequence
```

The cleanup query compares this *local* time against `date('now')`, which is UTC. That is a small timezone bug in the original.

**No import.** Clipjump Rust does not import an existing Clipjump folder (decided). The storage notes above are reference only.

---

## 3. MVP scope (v0.1) and later milestones

**v0.1, "it replaces Clipjump for daily copy/paste"**
1. Clipboard monitoring: text (Unicode, plus HTML and RTF kept alongside), images (DIB/PNG) and file lists (CF_HDROP). It skips our own writes and content that apps mark as excluded, such as password managers.
2. Persistent storage of clips in channel 0. The size limit is configurable and unlimited by default. A clip identical to the newest one is not stored again.
3. **Paste mode:**
   - Ctrl+V; V / C to cycle with wrap-around; Ctrl release pastes.
   - X cycles Cancel / Delete. Move, Copy and Delete-all come in v0.3 with channels.
   - Shift for pop.
   - A and 1..9 navigation.
   - `PreserveClipPos` behavior.
   - A preview popup with text (first N characters, with type and index header) or an image thumbnail. It appears immediately, as in the original (`preview_delay_ms = 0`).
4. **Tray icon** with the tooltip `Clipjump Rust {Default} — n clips`. Menu items:
   - Disable / Enable;
   - Incognito: comes with history in v0.4 (decision 15);
   - Run at startup;
   - Settings, Open data folder;
   - About, Exit.
5. **Settings:** a native Settings dialog, backed by `clipjump-rs.toml` next to the exe (§6). Every setting is in the dialog; the app also reloads the file automatically after hand edits. (Until M8 the tray also had "Edit settings file" and "Reload settings"; decision 19.)
6. Portable data location, single instance, logging behind `--debug`.

Milestone order follows daily use: paste formats come first after v0.1.

**v0.2: paste formats and the rest of paste mode**
- Paste formats: Z cycles them in PM; formats that can be previewed re-render the preview.
  - Common Formats chooser.
  - Trim formatting, Sentence case, UPPER/lower, Trim whitespace.
  - Numbered/HTML/BBCode list, DeHTML/UnHTML.
  - Regex replace (`regex-lite`).
  - Settings: default format, revert to default after paste.
- Paste mode extras within one channel:
  - fixed clips (Space), tags (T), Q, S, E (export);
  - multi-paste (Enter), F1 help.

**v0.3: channels and Action Mode**
- Channels:
  - Up/Down in PM;
  - Move/Copy to a channel through a small chooser;
  - Delete-all with confirmation;
  - protected `_` channels, `pit`, PitSwap.
- Action Mode and One-time stop.

**v0.4: history and search**
- History DB with retention.
- History window: ListView, search, preview, insta-paste, delete, clear.
- Search-paste mode (F).

**v0.5: tools and polish**
- Edit clip (H) in an external editor.
- Copy file path, folder path and file data. Hold clip.
- Ignore-windows UI with a "pick window" option, and per-app ignore lists by exe name as well as class.
- Channel Organizer.
- Win-based shortcuts option.

**v0.6: administrator windows (M9)**
- Paste mode in windows of programs running as administrator. Windows' UIPI hides their keys from a program that isn't elevated and drops its simulated keys, so until then Ctrl+V there is a normal paste (M2).
- Built as an optional installed variant (the `uiaccess` cargo feature) with `uiAccess="true"` in the manifest: signed with a self-signed certificate trusted on the machine and installed under Program Files, with data in `%APPDATA%`. The portable exe stays as it is. Scripts in `tools\uiaccess` build and sign it (as the user) and install and uninstall it (as administrator). Decision 20 has the details.
- Running the whole app as administrator already works, but where UAC asks for a separate admin account (the developer's machine), it would run as that other account, prompt at every start and can't start at logon.
- Check first that the organization allows trusting the certificate. Measured on the developer's machine (domain-joined): Smart App Control off, user-mode code integrity not enforced, AppLocker in audit mode, no policy protecting the root store, `EnableSecureUIAPaths` = 1. None of these blocks it; whether the organization allows it is a question for its IT.

**v0.7: installer (M10)**

One setup program, `clipjump-rs-setup-<version>.exe`, that installs Clipjump Rust either just for you, without administrator rights, or as administrator for all users, which also does what M9's `install.ps1` does. The plain exe stays available for portable use.

- **Tool: NSIS** (Nullsoft Scriptable Install System, zlib/libpng license, free with no fees or requests to pay; installed with `winget install NSIS.NSIS`). It writes small setups with LZMA compression, has a Modern UI and a silent mode, and makes the uninstaller. Not chosen:
  - Inno Setup: open source, but since 6.5 (2025) its makers ask commercial users to buy a license.
  - WiX: the MSI route, but WiX 6 and later come with an Open Source Maintenance Fee for revenue-generating use (and WiX 7 an EULA to accept). One MSI that is either per-user or per-machine is also awkward.
- **The choice, on the first page:** "Just for me" (the default, no administrator rights) or "For all users (needs an administrator; paste mode also works in programs running as administrator)".
- **Setup always starts as the user and elevates only for the all-users part.** Where UAC asks for a separate administrator account (the developer's machine), an elevated setup runs as that other account, and its `HKCU`, `%APPDATA%` and Start menu are that account's. So the setup runs with `RequestExecutionLevel user`. For all users it starts a second copy of itself with "runas" (one UAC prompt) to do only the machine-wide steps, and waits for it. Everything about the user (starting the app, the Run entry at uninstall, deleting data) stays in the first copy, as the user. NSIS's own `MultiUser.nsh` assumes that the user who installs is the administrator, so it isn't used as it is; a small self-written equivalent does the two steps.
- **Just for me:**
  - Installs the portable build (no UI access) to `%LOCALAPPDATA%\Programs\Clipjump Rust\`, with a marker file `clipjump-rs.installed` beside it so the app keeps its data in `%APPDATA%\clipjump-rs` (see app changes), a Start menu entry in the user's Programs, and an uninstall entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\clipjump-rs` (Settings > Apps lists it).
  - Paste mode in administrator windows: Ctrl+V passes through, as with the portable exe. The finish page says so and that the all-users install changes it.
- **For all users** (the elevated part):
  - Installs the `uiaccess` build to `C:\Program Files\Clipjump Rust\`, a Start menu entry for all users and an uninstall entry under `HKLM`.
  - **Signs the exe on this computer, with a key that is then destroyed.** The setup ships the uiaccess exe unsigned. On install, Windows PowerShell 5.1 (in every Windows 10 and 11) makes a fresh self-signed code-signing certificate in `Cert:\LocalMachine\My` (`CN=Clipjump Rust (this computer)`, an end entity, code signing only), signs the installed exe with `Set-AuthenticodeSignature`, puts the certificate (no key) into `Cert:\LocalMachine\Root`, and deletes the certificate and its private key from `My`. No key exists afterwards, so nothing else can ever be signed with a certificate this computer trusts, and no key of the developer's is trusted on anyone's computer. This replaces M9's long-lived key in the user's store. Each update repeats it and removes the previous certificate of that name from `Root`, along with M9's `CN=Clipjump Rust local code signing` if it is there.
  - Then it checks that Windows accepts the signature (`Get-AuthenticodeSignature` says `Valid`) and stops with an error if it doesn't.
  - The script (`tools\installer\sign.ps1`, extracted to the elevated account's temporary folder) goes to PowerShell as `-NoProfile -NonInteractive -Command "Invoke-Expression (Get-Content -Raw -LiteralPath $env:CJRS_SCRIPT)"`, with its inputs in environment variables, which the execution policy doesn't block. (Planned as `-EncodedCommand`, but NSIS strings hold 1,024 characters, too few for the encoded script.) It fails if application control (WDAC or AppLocker in enforce mode) puts PowerShell in Constrained Language Mode; the setup then says so and leaves nothing half-installed. Organizations may also forbid adding roots; the all-users page says that it does.
- **Updates and the other mode:**
  - Running a newer setup updates in place, in the mode already installed.
  - If the other mode is installed (or an M9 install by `install.ps1`, which is the same folder), the setup offers to remove it first, so only one copy starts.
  - A running copy is asked to exit first (new `--exit`, below); the setup waits up to 5 s and otherwise asks you to exit it.
- **Finish page:** "Start Clipjump Rust", which starts it as the user, never as the administrator account. Run at startup stays the app's tray setting; the setup doesn't write the Run entry, because the app removes a Run entry that its own setting doesn't want.
- **Uninstall** (Settings > Apps; the Start menu has one shortcut and no folder, decision 21):
  - Asks the running copy to exit.
  - Removes the files, shortcuts and uninstall entry. For all users it elevates the same way, and also removes the trusted certificate.
  - As the user, removes the Run entry if it points at the installed exe.
  - Asks "Also delete your clips and settings?" (default No) and then deletes `%APPDATA%\clipjump-rs`.
- **Silent use:** `/S` with `/CurrentUser` or `/AllUsers` (the latter from an elevated prompt), and `/D=<folder>` for another folder. Uninstall: `/S`, keeping data unless `/DeleteData`.
- **App changes:**
  - `paths.rs`: a `clipjump-rs.installed` file next to the exe means %APPDATA% mode, like the uiaccess build.
  - `--exit`: finds the running copy (window class `clipjump-rs.main`) and posts it a registered "please exit" message, which `ChangeWindowMessageFilterEx` lets through from the elevated setup, then waits for it to end. The app exits as from the tray menu. It returns 0 if nothing was running or it exited.
  - About shows "Installed for you" or "Installed for all users".
- **Build:** `tools\installer\build.ps1` builds both exes (the uiaccess one in its own target folder, unsigned), passes the version from `Cargo.toml` to the script, and runs `makensis` on `tools\installer\clipjump-rs.nsi`, giving `target\installer\clipjump-rs-setup-<version>.exe`. The setup itself is unsigned until there is real code signing (§7). A downloaded copy therefore gets SmartScreen's "Windows protected your PC", and NSIS setups sometimes trip AV heuristics.
- **M9's scripts:** `tools\uiaccess` is removed; its build step is the uiaccess part of the installer's build, without signing. The README says how to delete M9's certificate from the user's own store.
- **Size:** measured at M10, 557.7 KB for version 0.5.0. NSIS's datablock optimizer and solid LZMA store the two nearly identical exes for little more than one.

**v0.7 (0.7.0): release pipeline (M11)**

Version 0.6.0 already covered M9 and M10, so the release pipeline is 0.7.0. It comes before the remaining features so that each later milestone has CI.

- **CI** (`.github/workflows/ci.yml`, GitHub Actions, `windows-latest`): on pushes to `main` and on pull requests, `cargo fmt --check`, clippy with `-D warnings` on the default, `bundled-sqlite` and `uiaccess` builds, the tests with and without bundled SQLite, the setup build (`tools\installer\build.ps1`), the import allowlist (`tools\release\check-imports.ps1`, M0 check 13 automated) and the sizes in the job summary. The exes and the setup are kept 14 days as workflow artifacts.
- **Releases** (`release.yml`): a pushed tag `vX.Y.Z` must match `Cargo.toml`, `Cargo.lock` and a dated CHANGELOG section (`tools\release\check.ps1`); the same tests and build run, `tools\release\package.ps1` packs `clipjump-rs-X.Y.Z-portable.zip`, `clipjump-rs-setup-X.Y.Z.exe` and `SHA256SUMS.txt`, and a **draft** GitHub Release gets them with the CHANGELOG section as its notes. It is published by hand after the manual checks. Run by hand with `dry_run`, it only builds. `tools\release\bump.ps1 X.Y.Z` sets a new version.
- **Build identity:** About's details and `--version` show the commit the exe was built from.
- **Authorship:** About credits droidgren and the original's author (§0); so do the version resource and Settings > Apps.
- **Check for updates**, only when chosen in the tray menu or About (decision 22).
- **`src/app.rs` split** into `src/app/`, with no change in behaviour, before M12 and M13 add to it.

**v0.8 (0.8.0): privacy and retention (M12)**

- **Limits for every channel:** a number of clips and an age in days. Channel 0's are the settings (`max_clips`, new `max_age_days`); the others' are in the database and set in the Channel Organizer (Limits...). Fixed clips are never deleted.
- **`keep_session = false`** starts channel 0 with only its fixed clips, as the original's `Keep_Session=0`.
- **Copies never to record:** `never_record` regular expressions and `skip_card_numbers` (a copy that is only a Luhn-valid card number). Neither recorded nor kept in the history.
- **Sensitive programs:** copies made in `sensitive_apps` are deleted after `sensitive_minutes` and never kept in the history.
- **Keys for Disable and Incognito** (`[hotkeys] disable`, `incognito`), Action Mode I for incognito, and the tray menu shows each item's key.
- **"Clear history..." and "Delete all clips..."** in the tray menu, each asking first with the count.
- **Secure delete:** `PRAGMA secure_delete` and a WAL checkpoint after deletes, so deleted clips don't stay in the database file.
- **The Settings dialog** gets "Delete after N days", the two keys and a "Privacy..." dialog of its own.
- Schema version 3 (`channel.max_age_days`, `clip.expires_utc`).

**v0.9 (0.9.0): power-user paste (M13)**

- **Quick paste:** `quick_paste` modifiers (none by default) with 1–9 or numpad 1–9 paste that clip of the active channel, or of `quick_paste_channel`, without paste mode. Ctrl+Alt alone (AltGr) and Win are refused.
- **Commands for the running copy:** `--paste <channel> <n>`, `--add <text>` or `--add -`, `--channel <n>`, `--clear <channel>`, `--clear-all <channel>`, sent with `WM_COPYDATA` and answered with an exit code.
- **Joining:** J in paste mode joins older clips to the one shown and pastes them as one new clip; the Organizer's Join does the same for the selected clips. Text only, oldest first, one per line.
- **Channel Organizer:** Find, New clip, Open in paste mode, Properties (with the stored formats' sizes), and several clips selected at once.
- No schema change.

**v0.10 (0.10.0): polish and accessibility (M14)**

- **Dark mode:** `[appearance] theme = "system" | "light" | "dark"`; "system" follows `AppsUseLightTheme` and `WM_SETTINGCHANGE` "ImmersiveColorSet". The popup (preview, notes, questions) and the search box have a light and a dark palette; dialogs get `DWMWA_USE_IMMERSIVE_DARK_MODE` and dark list views. The rest stays light.
- **Screen readers:** the popup raises `UiaRaiseNotificationEvent` from a minimal `IRawElementProviderSimple`; `UIAutomationCore.dll` is loaded at run time, only with a screen reader.
- **Preview settings:** `preview_font_size`, `preview_lines`, `preview_footer` (program and age), in a Settings > Appearance... dialog.
- **Maintenance** in the tray: Compact database (`VACUUM`), Back up... (`VACUUM INTO`), Restore... (checked, staged, swapped in at the next start, with a restart through `--after <pid>`). About details gives the database's size.
- No schema change; a new settings section.

**0.11.0: password managers in the browser, preview colors** (not a milestone; decision 26)

- **`sensitive_titles`:** a copy made while the window in front has a title containing one of these texts is handled as one from `sensitive_apps`.
- **`sensitive_browser_popups`:** the same for a copy made in an extension's popup in a Chromium browser (Bitwarden's toolbar popup has no title).
- **`preview_theme`:** the colors of the preview, the notes and the search box, apart from the title bars and lists (`theme`).
- No schema change; three new settings.

**Drop**
- AHK plugins and the plugin manager.
- `ClipjumpCustom.ini` scripting. Replace it with plain `[hotkeys]` entries in the TOML file, such as `disable = "Ctrl+Alt+Shift+F12"`, bound to built-in actions.
- Importing an existing Clipjump folder (clips, channels, history, settings).
- Translations.
- The `WM_COPYDATA` API. M13 adds a small command line instead, such as `clipjump-rs.exe --paste 0 3` (decision 24).
- Update checker (SourceForge; M11 adds a manual check against GitHub instead, decision 22), CHM help, Priority, RAM_Flush, the Clipjump Controller, the INI editor, translation cleaner and history-path cleaner.
- The hotPaste hotstrings, which would need a text-expansion engine and are out of scope. M13's quick paste (a key and a digit) covers pasting a clip without paste mode.
- The Excel-specific hacks, unless testing shows they are still needed on current Office.

---

## 4. Win32 mapping (MVP)

| Feature | API / approach |
|---|---|
| Hidden app window | `RegisterClassExW` + `CreateWindowExW` as a hidden top-level `WS_POPUP`, not message-only, because message-only windows miss the `TaskbarCreated` broadcast. |
| Clipboard change notification | `AddClipboardFormatListener(hwnd)` → `WM_CLIPBOARDUPDATE`. Debounce with `SetTimer` (~60 ms) and read the final state. |
| Read clipboard | `OpenClipboard` with retry and backoff (~10 tries, 10→80 ms), `EnumClipboardFormats`, `GetClipboardFormatNameW`, `GetClipboardData` + `GlobalLock`/`GlobalSize`, then `CloseClipboard` right away. |
| Write clipboard | `OpenClipboard(hwnd)`, `EmptyClipboard`, `GlobalAlloc(GMEM_MOVEABLE)` + `SetClipboardData` per format, `CloseClipboard`. Then record `GetClipboardSequenceNumber()`. |
| Recognize our own writes | The sequence number recorded at write time, plus `GetClipboardOwner() == our hwnd` (see §5.4). |
| Respect "don't record" markers | Formats `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, and `CanIncludeInClipboardHistory` = 0 (DWORD) are checked with `IsClipboardFormatAvailable`. On by default; `skip_private = false` (since 0.10.1, Settings > Privacy...) records such copies too. |
| Password managers that can't mark copies | `GetForegroundWindow`, then `GetWindowTextW` (reads the stored title of another program's window without sending it a message) for `sensitive_titles`, and `GetWindow(GW_OWNER)` with the class and exe for `sensitive_browser_popups` (since 0.11.0). Read only when those settings are in use. |
| Images | WIC (`IWICImagingFactory`): DIB/DIBV5 → PNG for storage, PNG → DIB for pasting, plus thumbnails. Zero added crates. |
| Paste-mode trigger and keys | A **`WH_KEYBOARD_LL` hook** on a dedicated thread (`SetWindowsHookExW`). Not `RegisterHotKey`. The hook can swallow V/C/X/… only while in PM, see Ctrl key-up instantly, skip our own injected keys (`LLKHF_INJECTED` + our `dwExtraInfo` tag), and leave AltGr alone (`Ctrl+RAlt` never triggers). `RegisterHotKey` can't see the Ctrl release. Registering Ctrl+C or Ctrl+X to read in-mode keys would break copy, and our own `SendInput` Ctrl+V would re-trigger the hotkey. |
| Detecting Ctrl release | In the hook: `WM_KEYUP` for `VK_LCONTROL`/`VK_RCONTROL` when neither Ctrl key is still down. Safety net: a 100 ms `SetTimer` checks `GetAsyncKeyState(VK_CONTROL)` while PM is open (this covers the secure desktop, lock and missed events), and `WTSRegisterSessionNotification` cancels PM on session lock. |
| Pasting | `SendInput` of Ctrl↓ V↓ V↑ Ctrl↑ with VK 0x56 and the scan code from `MapVirtualKeyW`, tagged with our `dwExtraInfo`. Any Shift, Alt or Win still held is released with injected key-ups first, so the app gets a clean Ctrl+V, not Ctrl+Shift+V (which means "paste plain" in some apps). |
| Preview popup | Layered topmost window: `WS_EX_LAYERED \| WS_EX_TOPMOST \| WS_EX_TOOLWINDOW \| WS_EX_NOACTIVATE \| WS_EX_TRANSPARENT`, shown with `SW_SHOWNOACTIVATE`. Focus never leaves the target app. Drawn with GDI `DrawTextW` and a WIC bitmap through `UpdateLayeredWindow` (32-bit DIB, rounded corners, alpha). |
| Preview placement and DPI | Near the mouse (`GetCursorPos`) as in the original, with a `preview_anchor = mouse \| caret \| fixed` option. Caret position comes from `GetGUIThreadInfo`. Clamp to `MonitorFromPoint`/`GetMonitorInfoW` work area. Size and fonts scale with `GetDpiForMonitor`. The manifest declares PerMonitorV2. |
| Tray icon | `Shell_NotifyIconW` (`NIM_ADD`, `NIF_MESSAGE\|NIF_ICON\|NIF_TIP`, `NOTIFYICON_VERSION_4`). It uses a `uID`, not a GUID, because a GUID is bound to the exe path, which breaks portability. It is re-added on `RegisterWindowMessageW("TaskbarCreated")`. The menu uses `CreatePopupMenu` + `TrackPopupMenuEx` with the `SetForegroundWindow` fix. |
| Copy toast ("Transferred to Clipjump Rust {Default}") | The same layered popup class, auto-hidden after 600 ms by a timer. No notification-center toasts. |
| Run at startup | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value (`RegSetValueExW`), rewritten with the current exe path at each start, which keeps it portable. |
| Single instance | `CreateMutexW("Local\\clipjump-rs")`. A second start finds the window (`FindWindowW` by class), posts it a message to show the tray menu or a toast, and exits. |
| Settings dialog | A dialog template in the `.rc` file (`DialogBoxParamW`), Common Controls v6, with `WM_DPICHANGED` handling. OK writes `clipjump-rs.toml` and applies the change at once (for example a new trigger key) without a restart. |
| Settings file reload | After hand edits: reloaded by a 2 s timer when the file's `GetFileTime` changes. That avoids a watcher thread. A parse error keeps the previous settings and shows a toast with the line number. |
| Resources | Icon, version info and manifest (PerMonitorV2, Common Controls v6, `asInvoker`, Win10/11 `supportedOS`, UTF-8 active code page, longPathAware), compiled by the `embed-resource` build-dependency. |

---

## 5. Architecture

### 5.1 Crates and expected size

These are **estimates** for an x86_64-pc-windows-msvc release build with `opt-level="z"`, `lto`, `codegen-units=1`, `panic="abort"`, `strip` and `+crt-static`. I can't build here because no Rust toolchain is installed. M0 measures the real numbers and puts them in a table in the README.

| Crate | Purpose | Expected size |
|---|---|---|
| (baseline) std + static CRT | | ~150–200 KB |
| `windows` (feature-gated: Foundation, WindowsAndMessaging, DataExchange, Memory, KeyboardAndMouse, Shell, Gdi, Imaging, Com, HiDpi, Registry, Threading, RemoteDesktop) | All Win32/COM | +30–80 KB. It is bindings only, so only the calls we use get linked. |
| SQLite via **Windows' own `winsqlite3.dll`**, loaded at runtime (see §6) | Clip store and history | ~+20–40 KB for our own thin FFI layer. The engine is the OS's. |
| `libsqlite3-sys` with `bundled`, **only behind the cargo feature `bundled-sqlite`** | Fallback if winsqlite3 proves unusable | +700–900 KB. Justified only as a fallback. |
| `toml_edit` (parse and display only; no serde, decision 15) | Settings file (§6) | +150–250 KB. Typed settings with defaults, errors with line numbers, and saves from the dialog that keep the user's comments and key order. Measured at M4: the exe grew by 210 KB, which includes the dialog and the rest of M4. |
| `embed-resource` | Build-dependency only | 0 KB at runtime, plus the icon (~20–40 KB). |
| `regex-lite` (v0.2, Regex replace format) | | +60–120 KB. The full `regex` crate (+400 KB–1 MB) is not justified. Measured at M5: the exe grew by 106 KB, which includes the two new windows and the rest of M5. |

**Expected total:** about **500–850 KB for v0.1** and about **0.9–1.3 MB with everything through v0.5**.

**Measured at M0** (table in the README): the skeleton is 272.5 KB, including the icon (PNG-compressed, 15 KB). std + static CRT alone is 201 KB. The winsqlite3 FFI adds 12 KB. Bundled SQLite adds 1,098 KB, more than the estimate above, which confirms it stays a fallback.

**Not used, and why:**
- `image`: +300 KB–1 MB. WIC is free.
- `chrono`: Win32 time functions are enough.
- `log`/`env_logger`: a 50-line file logger is enough.
- UPX: it shrinks the exe but makes AV false positives much more likely.

**Lightweight UI crates I considered and rejected:**
- `native-windows-gui`: +300–600 KB, unmaintained since 2021.
- `winsafe`: +100–300 KB. It duplicates `windows` and is still a thin wrapper.
- `egui`/`iced`/`slint`: 2–10 MB, and they need GPU or software rendering.

Plain Win32 with a few dialog templates in the `.rc` file (Settings, Channel chooser) is enough. If v0.4's History window proves too painful, `winsafe` is the fallback, and I'd ask you first.

### 5.2 Modules

```
src/
  main.rs          entry: paths, single instance, logger, start threads, message loop
  paths.rs         portable detection: exe dir writable? else %APPDATA%\clipjump-rs
  settings.rs      typed Settings struct (defaults, validation) + TOML load/save via toml_edit (pure)
  settings_dlg.rs  native Settings dialog
  hotkey.rs        "Ctrl+V" <-> vk (pure)
  startup.rs       Run at startup (HKCU Run value)
  caret.rs         where the text cursor is, for preview_anchor = "caret"
  app.rs           App state + hidden window proc; owns everything on the UI thread
  clipboard.rs     read/write formats, retries, exclusion markers, ownership checks
  capture.rs       classify (text/image/files), dedupe hash, build NewClip (pure where possible)
  hook.rs          LL keyboard hook thread; atomics shared with app
  pastemode.rs     PURE state machine: (State, Event) -> (State, Vec<Effect>)
  paste.rs         SendInput sequences, modifier release
  preview.rs       layered popup window: text + image rendering, placement, DPI
  tray.rs          Shell_NotifyIcon + menu
  store/
    mod.rs         Store API (narrow): add, list_channel, get_formats, delete, move, set_fixed, ...
    sqlite.rs      ~20-function FFI table (winsqlite3 via LoadLibraryExW, or bundled)
    schema.rs      migrations (PRAGMA user_version)
  imaging.rs       WIC: DIB<->PNG, thumbnails
  strings.rs       English UI strings in one place
  formats.rs       (v0.2) paste formats - pure text transforms
  model.rs         Clip, ClipMeta, Channel, ChannelState (cursor, fixed positions) - pure
```

### 5.3 Threading model

1. **UI thread (main).** Runs the hidden window, the message loop, clipboard listener, tray, preview, timers, `SendInput` and the paste-mode state machine. All mutable app state lives here, single-threaded and without locks.
2. **Hook thread.** Runs `SetWindowsHookExW(WH_KEYBOARD_LL)` plus its own `GetMessage` loop. The callback reads only atomics: `mode` (Idle / PasteMode / Disabled), the trigger VK, a 256-bit "consumed keys" mask, and a cached "foreground is ignored" flag that the UI thread refreshes on `EVENT_SYSTEM_FOREGROUND` through `SetWinEventHook`. It decides to swallow or pass in O(1), posts a `WM_APP` message to the UI window, and returns. It never takes a lock, allocates, or does I/O. The thread runs at `THREAD_PRIORITY_TIME_CRITICAL`.
3. **Worker thread** (std thread + `mpsc`). Handles clipboard **reads**, PNG encoding, thumbnails, DB writes and retention cleanup, all off the UI thread.
   - Reads happen here because `GetClipboardData` blocks while the source app renders delayed formats (Excel can take seconds).
   - The UI thread keeps an in-memory `Vec<ClipMeta>` per channel, holding the id, kind, size, fixed flag, tags, a 300-character preview and the thumbnail id. Paste-mode navigation therefore never touches the disk. Full formats are loaded only at commit, from a second read-only DB connection (WAL allows it).

### 5.4 Ignoring changes we caused

- **Sequence number.** After every clipboard write, the UI thread records `GetClipboardSequenceNumber()`. A `WM_CLIPBOARDUPDATE` whose sequence equals that value is ours and is skipped.
- **Owner check.** If `GetClipboardOwner()` is our hwnd, skip.
- **Paste-time writes.** In paste mode we **do not touch the clipboard while browsing**. This differs from the original, which loads every visited clip. We write once at commit. If the chosen clip is the newest one and the live clipboard sequence is still the one we captured, we don't write at all and just send Ctrl+V. That preserves every format of the live clipboard, including delayed-rendered ones. Cancel therefore needs no restore.
- **Pause flag.** A `suppress_until` tick covers internal operations such as "S" (to the system clipboard) and Sync.
- **Unrecorded clipboard (added in M2).** The app remembers the sequence number at which the clipboard last held a recorded clip (a capture, a duplicate of the newest clip, our own write) or was empty. If the sequence differs when paste mode opens, the clipboard holds something not recorded: a password marked private, a copy not yet read, a format that isn't recorded (since M3 only that, not images or files), or whatever was there at startup. Paste mode then shows an extra first entry, "Clipboard", without its contents; releasing Ctrl on it sends a plain Ctrl+V. So a Ctrl+V tap always pastes what is really on the clipboard. The original records every copy and doesn't need this. A start-up probe checks whether the clipboard already holds the newest clip.

### 5.5 Data model

```rust
struct Channel { id: u32, name: String, position: u32, max_clips: Option<u32> }   // name "_x" = protected, "pit" = no history
struct ClipMeta {
  id: i64, channel: u32, created_utc: i64,
  kind: Kind /* Text | Image | Files | Other */, size: u64,
  preview: String /* first ~300 chars, or file names */, fixed: bool, tags: String,
  hash: [u8; 16] /* dedupe */, source_exe: Option<String>,
}
struct ClipFormat { name: String /* registered name or "CF_13" */, data: Vec<u8> }  // names, never raw IDs
struct ChannelState { clips: Vec<ClipMeta> /* index 0 = newest */, cursor: usize }  // fixed clips keep their index on insert
```

**Paste-mode state machine** (pure, unit-tested):

```
State: Idle | Active { ch, cursor, sub: Paste|Cancel|Delete|Move|Copy|DeleteAll, pop: bool, fmt: usize, multi: bool }
Events: Trigger, Key(vk), ShiftChanged(bool), Release, Timeout
Effects: ShowPreview(clip), HidePreview, SetSubmodeTip, Paste{clip, fmt}, Delete{clip}, Restore, ChooseChannel{...}, ...
```

---

## 6. Storage

| | SQLite, bundled (`rusqlite`/`libsqlite3-sys`) | **SQLite via Windows `winsqlite3.dll`** | Own format (files + append-only index) |
|---|---|---|---|
| Size cost | +700–900 KB | **~+30 KB** (own FFI), engine from the OS | ~+20–40 KB |
| Robustness | ACID, WAL, crash-safe | Same engine | We would have to write it: tmp+rename, CRC'd journal, recovery, compaction. Risk of subtle bugs. |
| Search | `LIKE`/`instr`, FTS5 trigram | Same. This machine has **3.53.4 with FTS5**. | Linear scan in memory, which is fine at our scale |
| Reorder, move, fixed, tags | One `UPDATE` in a transaction | Same | Index rewrite |
| Version control | We pin it | **The OS decides.** Every Win10/11 has it, but its version varies and it is not documented as a public API (it does ship with an import library in the Windows SDK). | n/a |

**Decided: SQLite through `winsqlite3.dll`.**
- **Loading:** `LoadLibraryExW(L"winsqlite3.dll", LOAD_LIBRARY_SEARCH_SYSTEM32)` plus `GetProcAddress` for the ~20 functions we use: `open_v2`, `prepare_v2`, `bind_*`, `step`, `column_*`, `finalize`, `exec`, `errmsg`, `close_v2`, `busy_timeout`, `changes`, `last_insert_rowid` and `libversion`.
- **Graceful failure:** a missing DLL or export gives a clear error message instead of an exe that won't start. Linking an import library would fail at load time.
- **Fallback:** the same function table can be filled from `libsqlite3-sys` (bundled) under the `bundled-sqlite` cargo feature.
- **SQL features:** only boring ones — no `localtime` (it is compiled out: `OMIT_LOCALTIME`) and no reliance on FTS5. Search filters in Rust first and moves to FTS5 trigram only if it proves slow.
- **Minimum version (fixed in M0): 3.24.0.** It is a feature floor, not a measured Windows 11 21H2 value: WAL, `user_version`, `sqlite3_close_v2` and UPSERT are all older. Don't use `RETURNING` (3.35), `STRICT` tables (3.37) or the `->`/`->>` JSON operators (3.38). M1 checks `sqlite3_libversion_number()` at startup and shows a clear error below the minimum. Measured here: 3.53.4 on Windows 11 24H2.
- **Bundled fallback note:** `libsqlite3-sys` 0.41's bindings don't export `sqlite3_close_v2`, so the bundled table maps `close_v2` to `sqlite3_close`. We finalize all statements before closing, which makes the two equivalent.

Schema sketch (`PRAGMA journal_mode=WAL; user_version=1`):

```sql
channel(id INTEGER PRIMARY KEY, name TEXT NOT NULL, position INTEGER, max_clips INTEGER,
        max_age_days INTEGER);  -- max_age_days: user_version 3 (M12)
clip(id INTEGER PRIMARY KEY, channel_id INTEGER, ord INTEGER, created_utc INTEGER, kind INTEGER,
     size INTEGER, preview TEXT, text TEXT, fixed INTEGER DEFAULT 0, tags TEXT, hash BLOB, source_exe TEXT,
     expires_utc INTEGER);  -- expires_utc: user_version 3 (M12), a sensitive program's copy
clip_format(clip_id INTEGER, name TEXT, data BLOB, PRIMARY KEY(clip_id, name));
thumb(clip_id INTEGER PRIMARY KEY, png BLOB);
history(id INTEGER PRIMARY KEY, created_utc INTEGER NOT NULL, kind INTEGER NOT NULL, size INTEGER NOT NULL,
        preview TEXT NOT NULL, text TEXT, data BLOB, source_exe TEXT);  -- user_version 2 (M7)
CREATE INDEX history_created ON history(created_utc);
```

`data` holds a file list's CF_HDROP or an image's PNG; `size` is what the entry takes in the database.

History stays separate from clips, as in the original, so deleting a clip doesn't erase history. Large payloads stay in the database for now. If file bloat becomes a problem (Clipjump's channel 1 holds 137 MB), payloads over 1 MB move to `data\blobs\<id>.bin`, which is a contained change.

**Data location (portable, decided)**
- If `<exe dir>\clipjump-rs.toml` exists, or the exe directory is writable (tested by creating and deleting a temporary file), settings and data go next to the exe: `clipjump-rs.toml` and `data\clipjump-rs.db`.
- Otherwise they go to `%APPDATA%\clipjump-rs\`.
- A `--data <dir>` flag overrides both, for tests.

**Settings file (decided)**

The settings file is our own design, not a copy of Clipjump's `settings.ini`.
- **Format:** TOML in UTF-8, read and written with `toml_edit` into one typed `Settings` struct. Each key is read by hand (decision 15).
- **Defaults:** missing keys get defaults. Unknown keys are warnings, not errors: they are logged and shown in a toast, since a misspelt key would otherwise be ignored without a word. The first run writes a commented default file.
- **Errors:** a wrong value or invalid TOML is an error that names its line. On a reload, a file with an error isn't applied at all; at startup, the wrong values keep their defaults.
- **Saving from the dialog** keeps the user's comments and key order: only values that changed are rewritten, each keeping the comment after it.
- **Style:** sections by feature, snake_case keys, real booleans and enums, readable hotkeys (`"Ctrl+Shift+A"`) instead of AHK symbols.

The keys as of M13 (the file the app writes explains each one):

```toml
[capture]
max_clips = 0             # channel 0; 0 = unlimited (other channels: Organizer, Limits...)
max_age_days = 0          # channel 0: delete clips older than this; 0 = never
keep_session = true       # false = channel 0 starts with only its fixed clips
skip_private = true       # false = record copies marked private (password managers) too
store_duplicates = false  # skip a clip identical to the newest one
copy_toast = true
copy_beep = false
ignore_apps = ["Clipjump.exe", "Clipjump_x64.exe"]  # exe names: clipboard owner or window in front
ignore_classes = []       # window classes of the window in front
win_shortcuts = false     # Win+C/Win+X copy and record; Ctrl+C/Ctrl+X don't record
never_record = []         # regular expressions: text copies never recorded
skip_card_numbers = false # never record a copy that is only a payment card number
sensitive_apps = []       # exe names whose copies are deleted after sensitive_minutes
sensitive_titles = []     # the same while the window in front has a title containing one
sensitive_browser_popups = false  # the same in a browser extension's popup (Chrome, Edge...)
sensitive_minutes = 5     # 1-1440

[paste_mode]
trigger = "Ctrl+V"        # Ctrl and a letter, digit, F1-F24 or Insert
preserve_position = true
preview_delay_ms = 0      # 0 = show at once, as in the original
preview_anchor = "mouse"  # mouse | caret | fixed
preview_x = 0             # with "fixed", in screen pixels
preview_y = 0
default_format = "none"   # or a format name such as "sentence_case"
revert_format = false     # back to default_format after each paste
cycle_formats = ["common", "trim_formatting", "sentence_case"]  # what Z steps through after "none"

[hotkeys]                 # work in any program; "" = no key
action_mode = "Ctrl+Shift+A"
pitswap = ""              # e.g. "Ctrl+Alt+P"
one_time_stop = ""
history = ""              # opens the History window
organizer = ""            # opens the Channel Organizer
hold_clip = ""            # copy without recording, and show it
copy_file_path = ""       # File Explorer: the selected files' paths
copy_folder_path = ""     # File Explorer: the open folder's path
copy_file_data = ""       # File Explorer: the selected file's contents
disable = ""              # Disable / enable (works while disabled)
incognito = ""            # Incognito on / off
quick_paste = ""          # modifiers such as "Ctrl+Alt+Shift": with 1-9 they paste that clip
quick_paste_channel = "active"  # or a channel number

[history]
keep_days = 30            # 0 = no history, and what is there is deleted
store_images = false      # images at preview size
close_after_paste = true

[edit]
text_editor = "notepad.exe"   # H in paste mode opens a clip in these
image_editor = "mspaint.exe"

[startup]
run_at_login = false

[appearance]
theme = "system"          # system | light | dark: title bars and lists
preview_theme = "same"    # same (as theme) | system | light | dark: preview, notes, search box
preview_font_size = 0     # points, 6-36; 0 = Windows' message font size
preview_lines = 12        # 1-40, and at most 250 characters
preview_footer = true     # a last line: the program and how long ago
```

---

## 7. Risks and unknowns

| Risk | Mitigation |
|---|---|
| **The LL hook is silently removed** after it exceeds `LowLevelHooksTimeout` (Windows 7 and later). | The hook does O(1) work on atomics; all real work happens on the UI thread. A watchdog compares `GetLastInputInfo().dwTime` with the last hook callback tick every 2 s; if input happened and the hook saw none, it reinstalls the hook and logs it. |
| **Elevated (admin) windows.** UIPI hides their keystrokes from our medium-integrity hook, and `SendInput` into them fails. | When the foreground window is elevated and we are not (checked with `OpenProcessToken`/`TokenElevation`), the hook passes Ctrl+V through untouched so paste still works (M2). Running the app as administrator lifts the limit. Since M9, an optional installed variant with UI access (`uiaccess` feature, signed, under Program Files) gets the keys and reaches those windows, so paste mode works there; the portable exe still passes Ctrl+V through. See §3 v0.6 and decisions 13 and 20. |
| **Secure desktop, lock screen, Ctrl+Alt+Del** while PM is open, so the Ctrl key-up is never seen. | `GetAsyncKeyState` poll plus `WTS_SESSION_LOCK` cancel PM. |
| **Clipboard locked** by another app (`OpenClipboard` fails). | Retry with backoff on the worker thread. Never hold the clipboard open while encoding. If all retries fail, log it and skip; never block. |
| **Delayed rendering.** Reading a format makes the source app render it (Excel or a big Photoshop selection can take seconds), or the source app exits mid-read. | Read only an allowlist (CF_UNICODETEXT, CF_LOCALE, CF_HDROP + `Preferred DropEffect`, CF_DIBV5/CF_DIB, PNG, `HTML Format`, `Rich Text Format`), with a per-format size cap (default 64 MB). Read on the worker thread. A "store all formats" option comes later. |
| **Rich formats on paste.** A wrong mix can make apps pick the wrong one. | Paste exactly the stored set, with no synthesis except PNG→CF_DIB for images. Tests cover Word, Outlook, Chrome, VS Code, Excel, Explorer and Terminal. |
| **Excel quirks** (marching ants, clipboard ownership; Clipjump has two hacks and Clipjump-plus a fix). | The test matrix includes Excel early, in M3. Add special cases only when a test shows the need. |
| **DPI and multi-monitor.** | PerMonitorV2 manifest, `WM_DPICHANGED`, and placement per monitor. Test at 100/150/200 % with mixed monitors. |
| **AV and SmartScreen false positives.** A keyboard hook plus clipboard reading plus `SendInput` looks like a keylogger. Rust binaries already get "Wacatac"-style hits. **Smart App Control** on Windows 11 blocks unsigned apps without reputation outright. | No UPX, a full version-info resource, no obfuscation. Code signing later: Azure Trusted Signing (~$10/month) or SignPath (free for open source). Submit releases to Microsoft Defender for analysis. Document the SAC limitation. The M10 setup (NSIS) is unsigned too, and NSIS setups are a common AV false-positive target: submit each setup to Defender as well. |
| **Running side by side with the original.** Both hook Ctrl+V, and the most recently installed hook runs first; AHK re-installs its hook on some actions, so the order can flip. Both record each other's clipboard writes. The original writes every visited clip to the clipboard and clears the clipboard at startup. | Don't run both with the same trigger. The default ignore-owner list contains `Clipjump.exe` and `Clipjump_x64.exe`, keyed on the process that owns the clipboard. For comparison runs, alternate between them: I exit your Clipjump after asking, and restart it afterwards. Coexistence checks give clipjump-rs a different trigger (`trigger`). See §8. |
| **AltGr layouts** (AltGr = LCtrl + RAlt) and IMEs. | Trigger only when Ctrl is down and Alt and Win are not. Ignore `VK_PROCESSKEY`. |
| **Injected input** from AutoHotkey, on-screen keyboards or remote tools. | By default we act only on physical keys and pass injected ones through. A setting can turn on handling of injected keys from other processes. |
| **Swallowed keys left "stuck"** in the target app. | Swallow a key's up event only if we swallowed its down event. Never swallow modifiers. |
| **winsqlite3 drift** (version or exports differ on older Windows 11 builds). | Load at runtime, check the version against a minimum fixed in M0, and keep the bundled fallback feature. Test in Windows Sandbox and on the oldest Windows 11 we can get (21H2). |
| **Privacy.** Passwords copied from password managers. | Exclusion markers are respected by default. Incognito and `pit` channel. |
| **The toolchain isn't installed on this machine** (no `rustc`/`cargo`). | M0 installs rustup and the MSVC build tools through `winget` (approved). |

---

## 8. Testing strategy

**Unit tests** (`cargo test`, pure code, no Win32):
- `pastemode.rs`: table-driven key sequences mirroring the original. Examples:
  - `Trigger,V,V,Release` → Paste clip 3;
  - `X,X,Release` → Delete;
  - `Enter` then `Release` → paste once, then cancel;
  - wrap-around at both ends;
  - empty channel;
  - Shift pop;
  - `1..9` with `-`;
  - `PreserveClipPos` on and off.
- `model.rs`: insertion with fixed clips (positions preserved), compaction (fixed clips survive), delete and renumber, move/copy between channels, cursor reset on capture.
- `settings.rs` / `hotkey.rs`: TOML load ↔ save round-trips that keep comments and key order, defaults for missing keys, warnings for unknown keys, errors with line numbers for invalid values, hotkey string parsing.
- `capture.rs`: classification, dedupe, exclusion-marker detection on synthetic format lists.
- `store/`: a DB in a temp dir; migrations; add/list/delete/move; reopen after a simulated crash (kill mid-transaction in a child process).
- `formats.rs` (v0.2): sentence case, trim, lists, DeHTML, regex replace, with Unicode cases.

**Integration tests on Windows** (`--ignored`, run on demand; they overwrite the real clipboard, so they save and restore it):
- clipboard read/write round-trip for each format;
- WIC PNG ↔ DIB;
- our-own-write detection;
- exclusion markers;
- hook install and uninstall;
- `SendInput` into a test window we create, which records the `WM_KEYDOWN`/`WM_PASTE` it receives.

**Manual checklist** (in `docs/manual-tests.md`, run per milestone). Notepad, Word, Chrome, VS Code, Windows Terminal, Excel, Explorer (files), Snipping Tool (images). Also:
- an elevated Notepad;
- 150 %+ DPI on a second monitor;
- the lock screen during PM;
- Explorer restart (the tray icon must come back);
- two instances started.

**"No runtime dependencies" check.** Run the release exe in **Windows Sandbox** (a clean OS with no VC++ redist) and check `dumpbin /dependents` (system DLLs only).

**Side-by-side comparison against the original.**
- **Hard rule:** I only stop or start your `Clipjump_x64.exe` after asking each time, and nothing under `D:\Tools\Clipjump_12.5_x64\` is ever written.
- **Setup:** copy the program files **without `cache\` and `settings.ini`** (exe, ahk, lib, plugins, icons, languages) to a scratch folder such as `%TEMP%\cj-ref\`. That gives a fresh reference instance with empty data, separate from your real one.
- **Procedure:**
  - Run a scripted scenario, written down in `docs/compare.md`: copy A/B/C; Ctrl+V×n; X cycles; Shift-pop; channel switch.
  - Run it **alternately**: reference Clipjump alone, then clipjump-rs alone.
  - Record the tooltip text, the resulting clip order and the pasted text.
  - At the start of a session I ask, then exit your real Clipjump. At the end I start it again from its install folder.
- **Simultaneous runs** are possible with clipjump-rs set to a different trigger. They are useful only to check that the two coexist, not to compare behavior.

---

## 9. Milestones

Each milestone ends with a runnable `target\release\clipjump-rs.exe` and a check you can do in under 5 minutes.

| # | Delivers | How you check it |
|---|---|---|
| **M0** Toolchain and skeleton | rustup + MSVC build tools; `cargo new`; release profile; manifest/icon/version resource; README (unofficial-port statement and links), LICENSE, NOTICE; single instance; tray icon with About/Exit; portable path detection; `--debug` log; git repo. **Measured size table** for the skeleton and for winsqlite3 FFI vs bundled. | Run the exe and see the tray icon. A second launch shows "already running". Explorer restart: the icon comes back. In Windows Sandbox, the exe runs with no redist. `dumpbin /dependents` lists only system DLLs. Size is in the README. |
| **M1** Capture text and persist | Clipboard listener; worker thread; SQLite store; text clips with dedupe; own-write and exclusion skipping; tray tooltip `{Default} n clips`; copy toast; `clipjump-rs --list` (prints metadata only). | Copy 3 texts: the tooltip says 3 and a toast appears each time. Copy the same text again: still 3. Copy a password from KeePass/Bitwarden: not recorded. Restart: still 3. |
| **M2** Paste mode, text | LL hook thread; pure state machine; text preview popup; V/C cycle with wrap; release pastes; X cycle Cancel/Delete; Shift pop; A and 1-9; PreserveClipPos; hook watchdog. | In Notepad: Ctrl+V tap = normal paste. Hold Ctrl, V,V, release: the 3rd-newest clip is pasted. X then release: nothing pasted, clipboard unchanged. X,X then release: clip deleted (count −1). AltGr+V on a Polish/German layout is unaffected. Ctrl+V into an elevated Notepad still does a normal paste. |
| **M3** Images, files, rich text | WIC PNG/DIB; thumbnails; image preview; CF_HDROP; HTML/RTF kept and pasted; DPI-correct popup. | Snip a screenshot, then Ctrl+V,V: the thumbnail shows and pastes into Paint. Copy 2 files in Explorer and paste them into another folder. Copy bold text from Word and paste it back bold. Move the popup to a 150 % monitor: sharp, correct size. |
| **M4** Settings and tray → **v0.1** | `clipjump-rs.toml` with typed defaults and validation; native Settings dialog; "Edit settings file" + auto-reload; Disable/Enable (icon change), Run at startup, Open data folder; optional channel-0 limit and compaction; `preview_anchor`; `trigger`. | In the Settings dialog, set the trigger to Ctrl+B and press OK: Ctrl+B is now the trigger, without restarting, and comments in the TOML file are still there. Put a typo in the file by hand: a toast names the line and the old settings stay. Disable: copies are no longer recorded and Ctrl+V is native. Startup: log off and on, and it is running. |
| **M5** → v0.2 | Paste formats (Z cycle, Common Formats chooser, all formats in §3 v0.2, default format, revert to default); fixed, tags, Q/S/E, multi-paste, F1 help. | Z cycles formats in PM; the preview shows the result; it pastes formatted. Regex replace turns `a-b` into `a_b`. The single-channel steps of `docs/compare.md` match the reference Clipjump. |
| **M6** → v0.3 | Channels (Up/Down, move/copy chooser, delete-all, protected, pit, PitSwap), Action Mode, one-time stop. | The channel steps of `docs/compare.md` match the reference Clipjump step by step. |
| **M7** → v0.4 | History DB, retention, History window, search-paste mode. | Copy 5 items, find one by search, insta-paste it. Set retention to 0 days and restart: history is empty. |
| **M8** → v0.5 | Edit clip, copy path/folder/file data, hold clip, ignore-windows UI, organizer, Win-shortcut option. | Edit a clip with H and paste the edited text. Add Notepad to the ignore list with "pick window": copies there aren't recorded. Reorder clips in the Organizer and see the new order in PM. |
| **M9** → v0.6 | Administrator windows: an optional installed `uiAccess` variant (signed, under Program Files) so paste mode works in elevated windows without running the app as administrator. | In Notepad started as administrator, hold Ctrl, V, V, release: the 2nd-newest clip is pasted. The portable exe still passes Ctrl+V through there. |
| **M10** → v0.7 | Installer (NSIS): one setup that installs just for you without administrator rights, or as administrator for all users with the M9 variant, signed on the computer with a key that is then destroyed. Uninstaller, updates in place, silent mode, `--exit`. | Without administrator rights, "Just for me": Clipjump Rust is in the Start menu and Settings > Apps, data in `%APPDATA%`, Ctrl+V in an administrator Notepad passes through. Uninstall it, then "For all users" with one UAC prompt: in Notepad started as administrator, hold Ctrl, V, V, release pastes the 2nd-newest clip, and `Cert:\LocalMachine\My` holds no Clipjump Rust key. A newer setup updates without asking for the mode again. Silent installs and uninstalls also pass in Windows Sandbox. |
| **M11** → 0.7.0 | Release pipeline: CI on every push and pull request, draft GitHub Releases from tags (zip, setup, SHA256SUMS.txt), the commit in About and `--version`, About's authorship, Check for updates (only when chosen), `src/app.rs` split into `src/app/`. | A pull request's CI run is green, with the sizes in its summary; a formatting error turns it red. Tagging v0.7.0 makes a draft release whose files match `SHA256SUMS.txt`. About > Show details and `--version` show the commit. Check for updates on an older build offers the newer release and opens its page. |
| **M12** → 0.8.0 | Privacy and retention: limits (number and age) for every channel, `keep_session`, `never_record` patterns and card numbers, sensitive programs whose copies expire, keys for Disable and Incognito, Action Mode I, "Clear history..." and "Delete all clips..." in the tray, secure delete, a Privacy dialog. Schema v3. | `never_record = ["^secret"]`: copying "secret 1" isn't recorded or in History, and the log names only the pattern's number. Notepad in `sensitive_apps` with 1 minute: its copy shows "Deleted in 1 min" in paste mode and is gone a minute later. Channel 1 limited to 3 clips in the Organizer keeps its 3 newest and a fixed one. After "Delete all clips...", a copied marker is in neither `clipjump-rs.db` nor its `-wal`. |
| **M13** → 0.9.0 | Power-user paste: quick paste (`quick_paste` modifiers with 1–9), commands for the running copy (`--paste`, `--add`, `--channel`, `--clear`, `--clear-all`), J in paste mode and the Organizer's Join, the Organizer's Find, New clip, Open in paste mode, Properties and multi-select. | With `quick_paste = "Ctrl+Alt+Shift"`, Ctrl+Alt+Shift+3 in Notepad pastes the 3rd clip, and AltGr+2 still types @. `"x" \| clipjump-rs --add -` adds a clip and exits 0; `--paste 7 1` with no channel 7 exits 3. Copy A, B, C, then Ctrl+V, J, J and release pastes A, B and C on three lines, which is then the newest clip. |
| **M14** → 0.10.0 | Polish and accessibility: dark mode (`theme`, light and dark palettes, dark title bars and lists), screen-reader announcements of the popup through UI Automation, `preview_font_size`, `preview_lines`, `preview_footer`, the Appearance dialog, Maintenance (Compact, Back up, Restore) and the database's size in About. | Windows set to Dark: the preview and the Organizer's title bar and clip list turn dark without a restart. With Narrator on, Ctrl+V, V reads each preview while Notepad keeps the focus. Back up, delete clips, Restore: Clipjump Rust restarts with them back and keeps `clipjump-rs.db.before-restore`. |

---

## 10. Decisions (settled 2026-12-14)

All open questions are answered. Kept here so the reasons stay with the plan.

1. **Exe name: `clipjump-rs.exe`.** On case-insensitive Windows, `clipjump.exe` would collide with the original's `Clipjump.exe` in Task Manager, Startup entries and per-exe AV or firewall rules. The name also signals "unofficial port", and it is cargo's default for the crate name.
2. **Storage: SQLite through Windows' `winsqlite3.dll`**, with a `bundled-sqlite` fallback feature (+~800 KB). The database lives next to the exe (`data\clipjump-rs.db`), with `%APPDATA%\clipjump-rs\` as the fallback when the exe folder isn't writable (§6).
3. **Channel 0 size limit: unlimited by default.** `max_clips` (0 = unlimited) and the compaction batch stay available as settings.
4. **Settings: a native dialog in v0.1**, backed by our own TOML file (`clipjump-rs.toml`, §6). It is not a copy of Clipjump's `settings.ini`.
5. **Consecutive duplicates: skipped** (`store_duplicates = false`). Re-copying the same thing doesn't push older clips down.
6. **Comparison runs: I exit your running Clipjump after asking each time**, run a fresh copy of the program files (no `cache\`, no settings) from a scratch folder as the reference, alternate with clipjump-rs, and restart your Clipjump at the end.
7. **License and assets: Apache-2.0, a new icon, English only.** No translations and nothing reused from either repo.
8. **Toolchain: approved.** Install rustup (stable, x86_64-pc-windows-msvc) and Visual Studio 2022 Build Tools (C++ workload + Windows 11 SDK) through `winget`, and run `git init` in `d:\clipjump-rs` at M0. No GitHub remote until you create one.
9. **Preview timing: immediate, as in the original** (`preview_delay_ms = 0`). A delay stays available as a setting.
10. **Import from Clipjump: dropped.**
11. **Milestone order: paste formats move to v0.2**, because they are the feature you use daily. Channels follow in v0.3, history in v0.4.
12. **Display name: "Clipjump Rust"** (decided after M0). It is used wherever people read the name: UI text, tray tooltip, About, version resource, README and NOTICE. Technical identifiers stay `clipjump-rs`: the exe name (decision 1), the crate, the GitHub repo, `clipjump-rs.toml`, `%APPDATA%\clipjump-rs`, the mutex and the window class. Where this plan says "clipjump-rs" in prose, it means the project.
13. **Administrator windows: deferred to M9** (decided 2026-12-15, after the M2 checks). Until then Ctrl+V in an elevated window is a normal paste. M9 looks at an installed `uiAccess` variant, because running as administrator means a separate admin account on the developer's machine (§3 v0.6).
14. **What M3 records** (decided 2026-12-15, while building M3; change it if daily use says otherwise).
    - **Kind order: files, then text, then image.** Text with an image beside it (cells copied from Excel) is a text clip and the image isn't read, because Excel renders it on request, which can take seconds. Blank text beside an image (Word puts a placeholder character in the text of a copied picture) gives an image clip.
    - **Rich text:** `HTML Format` and `Rich Text Format` are kept with the text, in the order the source app offered them (Word offers RTF first). The duplicate check compares the text only, because Word's HTML differs on every copy, even of unchanged text (found in the M3 manual checks, test 11). When the same text is copied again with other formatting, the newest clip's formats are replaced, so it always holds what was copied last; bold and italic versions of the same words are not two clips.
    - **Images** are stored as PNG: the source's own `PNG` if it offered one (keeps transparency), else CF_DIB encoded with WIC. The duplicate check hashes the decoded pixels, so a PNG and a bitmap of the same picture are one clip. Images larger than 960 x 720 get a thumbnail for the preview. Pasting writes the PNG plus a 24-bit CF_DIB made from it (over white), for Paint and other bitmap-only programs.
    - **Files are always pasted as a copy.** `Preferred DropEffect` is stored as "copy" even after a cut. A cut in Explorer followed straight by Ctrl+V still moves, because the clipboard isn't rewritten then; but pasting an older file clip never moves files away from where they are.
15. **Settings and tray in M4** (decided 2026-12-15, while building M4; change any of them if daily use says otherwise).
    - **No serde.** The settings file is read key by key over `toml_edit`. With a dozen keys that is short, and every error can name the line of the wrong value. Unknown keys are warnings that show in a toast, so a misspelt key doesn't go unnoticed.
    - **A file with an error is not applied** when it is reloaded: the settings in effect stay, and a toast names the line. At startup there are no settings in effect yet, so only the wrong values fall back to their defaults.
    - **`max_clips` is the most clips kept, checked after every capture and whenever the setting changes.** The original deletes in batches (`Threshold`) to save renumbering files; one SQL statement per capture makes that unnecessary, so there is no batch setting. Fixed clips (v0.2) are never deleted by it, but they count. The Settings dialog asks before a lower limit deletes clips; a hand edit doesn't.
    - **`ignore_apps` replaces `ignore_windows` for now:** exe names of the program that owns the clipboard, matched when a copy is recorded. Window classes, a "pick window" button and passing Ctrl+V through in chosen windows are v0.5 (M8), as planned.
    - **The trigger is Ctrl plus one key:** a letter, a digit, F1–F24 or Insert, other than C, X, A and 1–9 (paste-mode keys). Punctuation is left out because its key codes depend on the keyboard layout.
    - **Disable is not saved.** It lasts until Enable or the next start, as in the original. The tray icon turns grey, copies aren't recorded and the trigger passes through.
    - **Incognito is not in the tray menu yet.** There is no history until v0.4, so the item would do nothing; it comes with history.
    - **Run at startup** is the `run_at_login` setting. The Run value is named `clipjump-rs` and holds the exe path, plus `--data` if one was given. Turning the setting off removes the value only if it points at this exe.
    - **"Edit settings file" opens Notepad**, as the original's "Advanced" link did; whatever is registered for `.toml` may not be a text editor. (Removed in M8, decision 19: every setting is in the dialog.)
16. **Paste formats and the rest of paste mode in M5** (decided 2026-12-15, while building M5; change any of them if daily use says otherwise).
    - **Z steps through `cycle_formats`**, after "none". The default is the original's three: Common Formats, Trim formatting, Sentence case. A `default_format` outside the list is added at its end. Changing the default also replaces the format in effect, so the next paste mode starts with it.
    - **The format lasts across paste modes** unless `revert_format` is on, as in the original (`revFormat2def`).
    - **Formats change text clips only.** Images, file lists and the "Clipboard" entry are pasted unchanged, with a note in the preview. **A formatted paste is plain text:** the HTML and RTF of the clip would no longer match the text.
    - **Trim formatting** follows the installed `noformatting` plugin: plain text with spaces, tabs, line breaks and no-break spaces removed from both ends. **UnHTML** removes tags before it decodes entities, so `&lt;b&gt;` stays as the text "<b>", and `<br>` becomes a line break. **DeHTML** doesn't turn non-ASCII characters into entities.
    - **Regex replace is only in Common Formats**, because it needs a search text. The window has separate Search for and Replace with fields, where the original read both from one two-line field. An invalid pattern shows the error and leaves the text unchanged. The window remembers its format and search text while the app runs.
    - **Common Formats with "None" and unedited text pastes the original clip**, with its formatting. Cancel pastes nothing.
    - **Enter (multi-paste) never pops.** During multi-paste, Common Formats pastes the clip unchanged on Enter; the window opens only when Ctrl is released. Releasing Ctrl after a multi-paste closes paste mode quietly, where the original shows "Cancelled". Enter sends only V while Ctrl is still held, so Ctrl isn't released under the user's finger.
    - **S** puts the clip on the clipboard unformatted. **E** writes `Documents\Clipjump Rust export N.txt` (UTF-8 text, or the paths of a file list) or `.png`, instead of the original's `exportN.cj`, which only Clipjump can read. An existing file is never overwritten.
    - **Fixed clips keep their number counted from the newest** when clips are added or moved, as in the original. **Q** moves a clip to the first place that isn't fixed. The duplicate check compares a copy with the newest clip that isn't fixed. Fixed clips are never deleted by `max_clips`.
    - **Tags** are words separated by spaces; extra spaces are removed. An empty field removes them. Tags are never written to the log.
    - **The trigger can't be Ctrl+Z, Q, S, E, T or F1** any more, since these are paste-mode keys.
    - **`--list` shows fixed clips and tags.**
17. **Channels and Action Mode in M6** (decided 2026-12-16, while building M6; change any of them if daily use says otherwise).
    - **One active channel for the whole app**, as in the original: copies go to it and paste mode opens on it. Up and Down in paste mode, Action Mode and PitSwap change it. The app starts on channel 0, and the active channel isn't saved. Only channel 0 is limited by `max_clips`.
    - **Up and Down wrap over the existing channels** and never make one. **Each channel remembers its paste-mode position** (`preserve_position`); without it, a channel remembers its position only until paste mode closes.
    - **New channels:** Action Mode with the digit one past the last channel, as in the original, or "(a new channel)" at the end of the Move/Copy list (an addition). A new channel is named by its number. **R in Action Mode renames the active channel** (an addition, since there is no Channel Organizer until M8). An empty name gives the number back. Deleting a channel waits for the Organizer (M8).
    - **X steps through Cancel, Delete, Move, Copy, Delete all**, as in the original. Move and Copy open a list of channels when Ctrl is released; the next channel is selected. The clip goes in newest, keeping its fixed mark and tags. A move to the clip's own channel moves it to the top. **Delete all** deletes fixed clips too, after a Y/N question.
    - **Questions that wait for a key** (Action Mode, Delete all, a protected channel) show in the preview popup, and only their keys are caught, with no Ctrl, Alt or Win held, as the original's `TT_Console`. Every other key reaches the program in front. Esc always means No or Close. There is no time limit. Copies made while a question is open are handled after it closes. The paste-mode trigger closes a question as Esc would.
    - **Protected channels** (a name starting with `_`) beep (2000 Hz, 200 ms) and ask Y (record here), N or Esc (don't record) or Insert (record in channel 0), as in the original.
    - **Action Mode in M6:** 0–9 (switch, or make the next channel), P (PitSwap), T (one-time stop), D (disable or enable), R (rename), E (Settings), F2 (the paste-mode keys), Esc. It lists the channels, the active one in brackets. Also in the tray menu. H, O, C, X, F, B and L come with the features they open (M7, M8); M (plugin manager) is dropped, and so is U (sync the clipboard): paste mode already offers an unrecorded clipboard as its "Clipboard" entry. A second press of the hotkey closes the menu.
    - **PitSwap** goes to the channel named `pit` (any case) and back to where it was; changing the channel in between forgets the way back. It says so if there is no `pit` channel. That `pit` is never written to history comes with history (M7).
    - **One-time stop is a toggle:** T again cancels it. The tray icon turns grey and the tooltip says so until a copy is skipped. Our own clipboard writes and an emptied clipboard don't use it up.
    - **`[hotkeys]`** are registered with `RegisterHotKey`, so they need Ctrl, Alt or Win, and they work while Clipjump Rust is disabled, as the original's Action Mode key does. They can't be Ctrl+C, Ctrl+X, the trigger or each other. A key that another program has gives a toast; it is tried again each time the settings are saved or reloaded.
    - **`--list` lists every channel.**
18. **History and search-paste mode in M7** (decided 2026-12-16, while building M7; change any of them if daily use says otherwise).
    - **The history is its own table**, as in the original, so deleting a clip doesn't delete its history. Text is kept as plain text only; a file list as its paths and CF_HDROP; images only with `store_images` (default off, as the original's `Store_Images=0`), at preview size (the thumbnail, at most 960 x 720). An entry's size is what it takes in the database.
    - **Retention:** `keep_days` defaults to 30, as the original's `Days_to_store`. 0 means no history: nothing is added and the existing entries are deleted (at startup and when the setting changes). Old entries are deleted at startup, after each copy, when the setting changes and every hour. The Settings dialog asks before fewer days delete entries; a hand edit doesn't.
    - **Never in the history:** copies to the channel named `pit` (any case), and copies made in **incognito** mode. Incognito is in the tray menu, isn't saved, and only adds "(incognito)" to the tooltip (no icon of its own).
    - **History window:** columns Clip, Copied, Size and From (the source program, an addition); newest first, any column sorts. One search box where every word must match, case-insensitive; there is no "partial" checkbox, because matching is always by part. Buttons Preview, Paste, Delete and Clear all (asks first). Keys as the original: Space or middle-click paste, Enter or double-click preview, Ctrl+C copy, Ctrl+E export, Del delete, F5 reload, Ctrl+F search; plus Ctrl+A and a right-click menu. Alt+C (hold clip) and Ctrl+H (edit) wait for M8. The window size isn't remembered.
    - **Paste from the History window** goes into the last window of another program that was in front. It isn't recorded as a copy, so paste mode shows it as the "Clipboard" entry. **Copy** is recorded like a copy made in another program. Several selected entries paste as one text, a line each (images and files count only alone). `close_after_paste` (the original's `HisCloseOnInstaPaste`) defaults to on; with it off, the window comes back to the front after the paste.
    - **Preview window:** text with a Find box (case-insensitive, wraps around), the search text from the History window filled in; or the image over white, fitted without enlarging. Copy, then it closes.
    - **Search-paste mode:** F in paste mode opens the box at the preview's top-left and the preview moves below it; the box takes the focus. It searches the text and tags of all channels (the preview text where a clip has no plain text), the active channel first and then the ones after it, newest first. Up is the next (older) match and Down the previous, as in the original. Enter pastes the match without changing the active channel; Common Formats opens its window as in paste mode. Ctrl+Enter pastes and stays. Ctrl+F goes back to paste mode on the match, switching channel. Esc cancels; **Home is not a cancel key** (it moves the cursor in the box). Clicking another window cancels too. With nothing typed the preview shows paste mode's clip; with no match it says "No match" and Enter does nothing. Releasing Ctrl doesn't paste, as in the original. The original's `startSearch` setting (open paste mode in search) isn't carried over.
    - **Keys:** Action Mode H opens the History window; `[hotkeys] history` has no default, as the original's `history_k`.
19. **Tools and polish in M8** (decided 2026-12-16, while building M8; change any of them if daily use says otherwise).
    - **Edit clip** is H in paste mode, Ctrl+H (or a button) in the Channel Organizer and Ctrl+H in the History window (text entries only). The clip is written to `%TEMP%\clipjump-rs-edit\Clipjump Rust clip N.txt` (UTF-8 with a BOM) or `.png`, and opened with `text_editor` (default `notepad.exe`) or `image_editor` (default `mspaint.exe`). **It doesn't wait for the editor**, as the original did: Windows 11's Notepad and Paint hand the file to a running copy and exit at once. Instead the file is looked at every second and **each save replaces the clip**. The watch ends when the editor that was started exits after running at least 3 seconds, when the same clip is edited again, or at exit (at most 16 at once). The folder is emptied at startup and at exit. An edited clip keeps its place, fixed mark, tags, time and source program; edited text is plain text (its HTML and RTF are dropped). Clips of copied files can't be edited. If the edited clip was on the clipboard, paste mode writes the new version.
    - **Hold clip** is Action Mode B and the `hold_clip` key, as the original's; Alt+C in the History window holds an entry. It sends Ctrl+C to the window in front and shows what arrives in the preview popup without recording it (one-time stop and the duplicate check don't apply; the ignore list and the privacy markers do). Insert records it in the active channel, F2 opens Common Formats on its text and pastes the result, Esc closes. **Ctrl+V while it shows opens paste mode as usual**, on its "Clipboard" entry, so releasing Ctrl pastes the held copy. Nothing copied within 1.5 seconds gives a note.
    - **Copy file paths, folder path and file contents** are Action Mode C, X and F and their keys (`copy_file_path`, `copy_folder_path`, `copy_file_data`). They ask File Explorer (the active tab) or the desktop through the shell's `IShellWindows`; elsewhere a note says they work there only (the original sent Ctrl+C or Alt+D instead). Paths go one per line, and the copy is recorded like any other. File contents need exactly one file: png, jpg, jpeg, bmp, gif, tif, tiff, ico and jxr files become an image, other files their text (UTF-8, UTF-16 with a BOM, else the ANSI code page; binary files and files over 32 MB are refused).
    - **The ignore list** is `ignore_apps` (exe names) and new `ignore_classes` (window classes). A copy is not recorded when the program that made it **or the window in front** is on the list, and Ctrl+V in such a window is a normal paste. Its window (Action Mode L, or "Programs to ignore..." in Settings) lists both, with "Pick a window" (click the window, then choose its program or its class), "Add a program...", "Add a window class..." and Remove.
    - **Channel Organizer** (Action Mode O, the tray menu, the `organizer` key): channels on the left, the selected one's clips on the right in paste-mode order, with position, size, date, program and tags. Channels: make active (Enter or double-click), new, rename (F2), delete (Del, asks first; later channels move down a number), move up and down (Alt+Up, Alt+Down; channel 0 stays first). Clips: preview, paste (into the window in front before, which stays in front), edit, move up and down (swapping neighbours, fixed clips too), move or copy to a channel (Alt+X, Alt+C), delete. **Not carried over:** the original's search box, new clip (Ctrl+N), clip properties and "open in paste mode".
    - **Win shortcuts** (`win_shortcuts`, default off) is the original's `winClipjump`: Win+C and Win+X copy and cut and the copy is recorded; Ctrl+C and Ctrl+X copy and cut without recording (paste mode shows it as its "Clipboard" entry). Win+C and Win+X then never reach Windows, and they can't be hotkeys. The original's `WinForPasteMode` (paste mode on Win+V) is not carried over: Win+V stays Windows' clipboard history.
    - **Keys:** Action Mode now has O, B, C, X, F and L too; all new hotkeys have no default, as in the original. Ctrl+H can no longer be the trigger, since H is a paste-mode key.
    - **Every setting is in the Settings dialog**, so the tray's "Edit settings file" and "Reload settings" and the dialog's "Edit settings file" button are gone. `cycle_formats`, the one setting the dialog lacked, gets "Formats for Z...": a list of the formats with check boxes (the ticked ones first, in their order) and Move up and Move down. The file is still reloaded when it changes on disk, so a hand edit still works.
20. **Administrator windows in M9** (decided 2026-12-16, while building M9; change any of them if daily use says otherwise).
    - **One program, two builds.** The `uiaccess` cargo feature only changes the manifest (`uiAccess="true"`) and the version resource's description ("(installed, UI access)"); everything else is decided at run time from the process token (`TokenUIAccess`), so the code paths are the same. Windows refuses to start that exe unless it is signed with a certificate that chains to a trusted root and sits in a secure folder (`EnableSecureUIAPaths`): started from `D:` it fails with error 740. The portable exe keeps `uiAccess="false"`.
    - **With UI access (or when running as administrator), nothing passes through for being elevated.** The hook sees the keys of elevated windows and `SendInput` reaches them, so paste mode, the hotkeys, Win shortcuts and hold clip work there. The ignore list still passes Ctrl+V through.
    - **Data always in `%APPDATA%\clipjump-rs`** for the installed build, never next to the exe, even when an administrator runs it and could write to Program Files. `--data` still wins. The portable copy's data is not moved; the README says how to copy it.
    - **Programs it starts don't inherit UI access.** A child of a UI-access process gets its token, UI access included, and could then type into elevated windows. So with UI access, the clip editor, "Open data folder" and About's links are started by File Explorer through the desktop's `Shell.Application` (`IShellDispatch2::ShellExecute`, the way Raymond Chen describes for starting a program unelevated), as from the Start menu. Then there is no process handle, so an edit is watched until the same clip is edited again or the app exits (Windows 11's Notepad and Paint hand the file over anyway). If File Explorer isn't running, nothing is started (for the editor and the data folder a note says so; About's links only log it); there is no fallback that would hand out UI access.
    - **The certificate:** self-signed, made by `tools\uiaccess\build.ps1` in the user's own store (`Cert:\CurrentUser\My`, `CN=Clipjump Rust local code signing`), RSA 3072, SHA-256, valid 10 years, key not exportable, code signing only, and an end entity (basic constraints CA=false, critical), so trusting it can't make it a certificate authority. Signatures have no timestamp, so nothing is sent to a timestamp server; they are valid until the certificate expires. `install.ps1` refuses a certificate with another subject, without the code-signing purpose, or that could act as a CA, and an exe that isn't signed with it.
    - **Install** (`install.ps1`, as administrator): the certificate goes into `Cert:\LocalMachine\Root` (an older one of the same name is replaced), the exe into `C:\Program Files\Clipjump Rust` with LICENSE and NOTICE, and a Start menu shortcut for all users. It touches nothing of the user's own (the administrator may be another account): Run at startup is the app's own setting, which points the Run entry at the installed exe when it starts. It refuses to run while the installed copy is running. `uninstall.ps1` removes the three; the user's data and the key in the user's store stay.
    - **Build:** `build.ps1` uses its own cargo target folder (in `%TEMP%` by default), so the portable `target\release` exe is never replaced by one that won't start, and writes the signed exe and the `.cer` (no key) to `target\uiaccess`. signtool comes from the newest installed Windows SDK.
    - **About** ("Show details", was "Show file locations") says whether paste mode works in programs running as administrator.
21. **The installer in M10** (decided 2026-12-17, while building M10; change any of them if daily use says otherwise).
    - **Files:** `tools\installer\clipjump-rs.nsi` (NSIS 3, Modern UI 2, the x86-unicode stub, which is all NSIS ships; it refuses Windows that isn't 64-bit and reaches 64-bit PowerShell through `Sysnative`), `sign.ps1` (the signing, run by the elevated part) and `build.ps1`. `tools\sandbox\test-installer.ps1` runs the silent checks in Windows Sandbox.
    - **Pages:** the mode page, progress, finish. No licence page (Apache-2.0 asks for no acceptance) and no folder page: `/D=` is for silent use, and for all users the folder must be under Program Files, where Windows grants UI access. **The mode page is a notice, not a choice, when exactly one mode is installed** ("updates it to version …"), so an update never asks for the mode again. It is a choice when neither or both are installed; with both, the one not chosen is removed after the other is installed. To change modes otherwise, uninstall first.
    - **A setup started as administrator offers only "For all users"** (and refuses `/CurrentUser`), unless that account has its own copy to update: "me" could be the administrator account rather than the person at the computer. Its finish page doesn't offer to start Clipjump Rust, which would run as the administrator.
    - **The elevated part** is the same setup started with `runas` (`ShellExecuteExW`, then waited for) as `/S /ElevatedInstall` or `/ElevatedRemove`, with `/ShowErrors` when the setup has a window, so it shows its own errors in full. Its exit codes: 0, 10 (the exe is in use, perhaps by another user's copy), 11 (signing failed), 12 (folder outside Program Files); a declined UAC prompt is `ERROR_CANCELLED` from `ShellExecuteExW`. The setup's own exit codes are 0 (done), 1 (cancelled) and 2 (failed).
    - **Order for all users:** the exe is signed in the elevated account's temporary folder; Program Files is written only once Windows says `Valid`, and older certificates leave the trusted roots only after the new exe is in place, so a failed update never leaves an exe that won't start. The certificate is valid 50 years: signatures have no timestamp, so its expiry is the exe's, and no key remains to sign again; each update makes a new one.
    - **A running copy** is asked to exit with `--exit` of the new portable exe, extracted to the setup's temporary folder, since the installed one may be too old to know it; the uninstaller uses the installed exe through the shell, which also starts the UI-access build. A copy that doesn't exit (an older version) gets a Retry/Cancel message. Before writing the exe the setup checks that it can, which also finds another user's running copy.
    - **The app:** a `clipjump-rs.installed` file next to the exe means "installed just for you" (data in `%APPDATA%`); the uiaccess build means "for all users". About's details say which. `--exit` finds the main window, posts the registered message `clipjump-rs.exit` (let through UIPI with `ChangeWindowMessageFilterEx`, so a setup at a lower integrity level reaches the UI-access copy) and waits up to 5 s on the process; it exits as Exit in the tray menu does.
    - **The uninstaller** decides the mode from the marker file. As the user it asks the running copy to exit, asks about deleting `%APPDATA%\clipjump-rs` (only after the removal succeeded) and removes the Run entry if it starts the uninstalled copy; other users' data and Run entries stay. For all users it runs itself again with `runas` for the files, shortcut, uninstall entry and trusted roots.
    - **Not done:** restarting Clipjump Rust after a silent update, and replacing an exe that another user's copy still runs (the setup asks for it to be exited).
    - **`sign.ps1` uses `X509Store`, not the `Cert:` drive,** to find and delete certificates and keys (since 0.10.1). On a computer where nothing had used `LocalMachine\My`, the drive didn't see the certificate `New-SelfSignedCertificate` had just made: deleting it by path failed, so the first install for all users failed (a second worked), and the failed run left the key behind until the next run. `tools\sandbox\test-installer.ps1` now installs for all users on the fresh computer first; its old first step, planting M9's certificate, had hidden this.
22. **The release pipeline in M11** (decided 2026-12-18 when planning M11, and while building it; change any of them if daily use says otherwise).
    - **The repo is public** (github.com/droidgren/clipjump-rs), so Actions minutes are free. No workflow uses a secret; pull requests from forks run with a read-only token, and only the release job gets `contents: write`.
    - **Releases stay unsigned for now** (§7 unchanged; SignPath isn't applied for). SmartScreen warns about the downloaded setup.
    - **Draft releases, published by hand.** A tag makes a draft with the CHANGELOG section as its notes; the developer checks the downloaded files (sums, Sandbox, About) and publishes it. GitHub's `releases/latest` never returns drafts or pre-releases, so Check for updates only offers a published release.
    - **The toolchain is pinned** in `rust-toolchain.toml` to 1.100, with clippy and rustfmt: the README's sizes were measured with it. Raise it on purpose and measure again. rustup installs it on first use.
    - **Check for updates runs only when chosen:** "Check for updates..." in the tray menu and a link in About. Nothing checks at startup or in the background, and there is no setting for it. It GETs `https://api.github.com/repos/droidgren/clipjump-rs/releases/latest` with WinHTTP (the `Win32_Networking_WinHttp` feature, no new crate; `winhttp.dll` joins the import allowlist), with the generic User-Agent `clipjump-rs/<version>`, the system's proxy settings and 10 s timeouts. It runs on a thread of its own, not the worker as planned, so a slow network can't hold up captures. The reply is read without serde (`update.rs`: the outer object's strings, then `X.Y.Z` compared, a pre-release before its release), and only a page under `https://github.com/droidgren/clipjump-rs/releases/` is opened. The result waits while paste mode, a search or a prompt is open. It cost 14 KB.
    - **About's authorship:** "Clipjump Rust by droidgren" with links to github.com/droidgren and the project, and "Originally made by Avi Aryan in AutoHotkey" with the original's two links. The "not affiliated" sentence leaves About and stays in the README and NOTICE (§0). The version resource's company and copyright, the setup's version keys and the Settings > Apps publisher name droidgren.
    - **Build identity:** `build.rs` sets `CJRS_COMMIT` to the first 7 characters of `GITHUB_SHA` in Actions, else `git rev-parse --short=7 HEAD` with `-dirty` if tracked files changed, else `unknown`. It reruns when `.git/HEAD` or the branch's ref changes. About's details start with `Build: 0.7.0 (abc1234)`; `--version` prints `Clipjump Rust 0.7.0 (abc1234)` to the console as `--list` does.
    - **`src/app.rs` became `src/app/`** by moving code unchanged: `mod.rs` (state, window, timers, worker events, deferred dialogs), `pastemode.rs`, `search.rs`, `channels.rs`, `prompt.rs`, `settings_apply.rs` and `commands.rs` (tray, tools, History and Organizer requests). Methods moved to a child are `pub(super)`; the children `use super::*`.
    - **No lint baseline was needed:** clippy found nothing on the three builds, and rustfmt changed only the split's own imports, so `main.rs` has no `allow`s.
    - **Release files:** the portable zip holds the exe, LICENSE, NOTICE, README.md and CHANGELOG.md. The unsigned UI-access exe is only inside the setup. `SHA256SUMS.txt` is in `sha256sum` format.

23. **Privacy and retention in M12** (decided 2026-12-18 when planning M12, and while building it; change any of them if daily use says otherwise).
    - **Channel 0's limits are the settings** (`max_clips` and the new `max_age_days`); its database row's limit columns are unused. Channels 1+ have their own in the database (`channel.max_clips`, which existed unused since M1, and `max_age_days`), none by default, and keep them when channels are reordered. The Organizer's "Limits..." (Alt+Enter on a channel, or its right-click menu) edits either, and for channel 0 saves the settings, so the Organizer and the Settings dialog always agree. Before a limit deletes clips, both ask with the count. Fixed clips are never deleted and count toward the number, as in decision 15.
    - **When limits apply:** a channel after a capture or a clip stored into it, after its limits change, and every channel at start, after the settings change and hourly (the timer that already tidied the history, now `Job::Tidy`).
    - **`keep_session = false`** deletes channel 0's unfixed clips at start, before the channels are loaded, so the settings now load first. Other channels and the history are untouched.
    - **Copies never to record** are text copies (not files or images) that match a `never_record` pattern (`regex-lite`, case-sensitive unless `(?i)`, at most 1,000 characters, each checked when the file is read and in the Privacy dialog, which names the line of a bad one) or, with `skip_card_numbers` (off by default), whose trimmed text is only 13–19 digits in groups split by single spaces or dashes and passes the Luhn check. A number inside a longer text is kept. They are checked before one-time stop, which a skipped copy doesn't use up. The log says `skipped (never_record #2)` or `(card number)`, never the text or the pattern. There is no toast for a skipped copy, as for ignored programs; hold clip shows such a copy, and Insert there to record it gives a toast instead.
    - **Sensitive programs** (`sensitive_apps`, matched as the ignore list matches: the clipboard owner's exe or the window in front) give the clip `expires_utc = now + sensitive_minutes` (1–1440, default 5), and the copy is never added to the history. A 30 s timer and the start delete expired clips. A fixed clip doesn't expire; unfixing one past its time deletes it at the next check. Moved, copied and edited clips keep their time. The Windows clipboard is left alone when the clip goes. Paste mode's details say "Deleted in N min", the Organizer's position column says "sensitive" and `--list` gives the time. The plan's "(expires)" in the preview header became the details line, which already lists fixed and tags.
    - **Keys:** `[hotkeys] disable` and `incognito`, none by default, so `settings::hotkeys` has 11 entries with the same clash checks; Disable is registered, so it works while disabled (decision 17). Action Mode I toggles incognito. The tray menu shows the keys of Action Mode, History, Channel Organizer, Incognito and Disable after a tab.
    - **"Clear history..." and "Delete all clips..."** are a group of their own in the tray menu. Each asks with a Yes/No box whose default is No and which gives the count ("Delete all 12 clips in all 3 channels, fixed ones too? The channels stay."). An empty history or no clips gives a toast instead.
    - **Secure delete:** `PRAGMA secure_delete = ON` on the read-write connection, read back and logged. After any job that deleted something (a clip, a channel, limits, expiry, `keep_session`, the history), `PRAGMA wal_checkpoint(TRUNCATE)` moves the zeroed pages into the database file and empties the log; a busy checkpoint (the History window reading) is logged and finished by the next one. A test checks a marker is gone from the file. It costs about 4 % (0.25 vs 0.26 ms for a 4 KB capture that also deletes one, measured with `secure_delete_cost`). Data deleted before 0.8.0 may stay in free pages until M14's database upkeep (VACUUM).
    - **The Settings dialog** (560 × 342 dialog units) gets "Delete after [ ] days" by the clip limit, two more key rows (14 units apart now), and a "Privacy..." button with a one-line summary, which opens its own dialog for `keep_session`, the patterns (one a line), card numbers, sensitive programs (one a line) and minutes. To fit, the Startup group became a checkbox and the editing group lost its note line. Limits get a small dialog of their own (`limits_dlg.rs`).
    - **Schema version 3** adds `channel.max_age_days` and `clip.expires_utc` (`ALTER TABLE ... ADD COLUMN`, NULL = none). 0.7.0 refuses a version 3 database as made by a newer Clipjump Rust.
    - **About, again** (asked for 2026-12-18): "Made by droidgren" over links to droidgren.github.io and the project, a blank line, "Originally made by Avi Aryan" over github.com/aviaryan/Clipjump, then the license and Check for updates. The SourceForge link and "in AutoHotkey" left About; the README and NOTICE still say "in AutoHotkey" (§0).
    - The exe grew by 34 KB, to 993.0 KB.
24. **Power-user paste in M13** (decided 2026-12-18 when planning M13, and while building it; change any of them if daily use says otherwise).
    - **Quick paste has no default key**, as every key added since M6. `quick_paste` holds modifiers only (`hotkey::Modifiers`), which need Ctrl or Alt. **Ctrl+Alt alone is refused**: it is AltGr on Swedish and most European layouts, and registering it with the digits would stop @ £ $ { [ ] } from being typed. Win is refused too, since Win with a digit, alone or with Shift, Ctrl or Alt, is the taskbar's. The 18 keys (1–9 and numpad 1–9, ids 21–29 and 31–39, `MOD_NOREPEAT`) are checked against the other hotkeys, and are unregistered while Clipjump Rust is disabled, unlike the other hotkeys (decision 17), so the keys reach programs again.
    - **Quick paste pastes clip n** in paste-mode order (1 = the newest) of the active channel or `quick_paste_channel`. It is ignored while paste mode, a search or a question is open or the session is locked; a missing channel or clip gives a toast. It uses `default_format` when that is a plain format, and the clip as copied for "none" and Common Formats, whose window would be in the way. Nothing is recorded or moved; the log has the channel and the number.
    - **The command line** (`src/remote.rs`): one command per call, `<channel>` a number or `active`. The client finds `clipjump-rs.main` and sends `WM_COPYDATA` (`dwData` = `0x434A_5201`, the name and arguments as NUL-separated UTF-16) with `SendMessageTimeoutW` (`SMTO_ABORTIFHUNG`, 5 s); the window procedure decodes it with a pure, tested function and returns `0x434A_0000` plus the exit code, so an older copy's 0 or 1 reads as "too old". Exit codes: 0 done, 1 not running, 2 a wrong command, 3 no such channel or clip, 4 not now (disabled for `--paste` and `--add`; paste mode, a search or a question open; a re-entered message), 5 failed. Errors go to the console: once the command line holds one of these options, argument errors too (with the usage, exit 2), instead of the usage box, so a script never waits on a window.
    - **`--add`** stores a text clip in the active channel through the worker's store job, with seq 0 and no history entry, so `never_record`, card numbers and the duplicate check apply as for a copy. `--add -` reads the input as UTF-8 (a BOM dropped, NULs removed, at most 32 MB). **`--clear`** deletes the unfixed clips (`Job::ClearUnfixed`) and **`--clear-all`** all of them; neither asks. `--channel` makes the channel one past the last, as Action Mode does. `--data` can't be combined with a command.
    - **No message-filter exception** for `WM_COPYDATA`, so a lower integrity level can't send commands, and the UI-access copy takes them only from a caller with UI access, since a medium-integrity program could otherwise borrow it to type into administrator windows. Windows refuses to start that exe from a console (error 740), so the README gives `Start-Process -Wait` and `start /wait`; a refused send says so.
    - **Joining** (`model::join_texts`): text clips only, oldest first, one per line; one trailing line break of each part is dropped, so no blank lines appear. In paste mode **J** joins the next older clip to the one shown and again the one after; the header says "Clips a to b of n, joined" and the preview shows the clips' previews joined. Any key but J, Z, F1 and Enter ends the join and does what it does (X cancels); Z formats the joined text; Shift at release deletes nothing. Releasing Ctrl or Enter pastes it (through `put_text`), and it is stored as a new clip with the clipboard's sequence number, so paste mode doesn't show it again as an unrecorded clipboard entry; with a format, the formatted text is pasted and the joined text stored. Common Formats opens its window on the joined text. A job with seq 0 (`--add`, New clip, Join in the Organizer) links nothing: `App::sync` ignores 0.
    - **J became a paste-mode key**, so the trigger can't be Ctrl+J any more; a file that has it is reported and keeps Ctrl+V.
    - **Organizer:** the clip list is multi-select (Ctrl+A selects all). Delete takes every selected clip and asks when there are several; Join (Ctrl+J) needs two or more, all text; the other commands need exactly one. **Find** (Ctrl+F, an edit box right of the clip list's label) filters as you type on every word in the text, tags and program, read once per channel; Enter moves to the clips, Esc clears it, and the label says "3 of 120 clips". **New clip** (Ctrl+N and the menu) asks in a multi-line box (template 112, `tags_dlg::ask_lines`, instead of the planned `text_dlg.rs`); there is no "New..." button, for lack of room. **Open in paste mode** (Ctrl+O) closes the Organizer, makes the channel active and gives the foreground back; with Ctrl still down it opens paste mode on the clip, otherwise the next paste mode in that channel starts on it (once) and a toast says so. **Properties** (Alt+Enter on a clip) is a message box with the channel and position, kind, when and where it was copied, its size, fixed, tags, expiry, and the stored formats with their sizes (`Store::format_sizes`; standard `CF_` ids named as Windows names them).
    - **The Settings dialog** has a quick paste row in the Paste mode group: the modifiers, "+ 1 to 9, from" and a channel list ("the active channel", then channels 0–9, and the current one if higher). The fixed-position note became one line to make room.
    - The exe grew by 42 KB, to 1,035.0 KB.
25. **Polish and accessibility in M14** (decided 2026-12-18 when planning M14, and while building it; change any of them if daily use says otherwise).
    - **Version 0.10.0, not 1.0.0:** the manual checks of M12, M13 and M14 are still to be run; 1.0.0 can follow them.
    - **`[appearance]` is a new section** at the end of the file: `theme` ("system" by default), `preview_font_size` (0 = Windows' message font; 6–36 points), `preview_lines` (12; 1–40, still at most 250 characters, as the stored preview is 300) and `preview_footer` (on). They are in a sub-dialog, **Settings > Appearance...** (template 113), as the Settings dialog has no room; the button sits left of OK and Cancel.
    - **Dark mode follows the outline:** "system" reads `AppsUseLightTheme` and, on `WM_SETTINGCHANGE` "ImmersiveColorSet" (the app window is a top-level window, so it gets the broadcast), reads it again and re-colors open dialogs. Popup colors became semantic (`popup::Tone`), resolved at draw time from `theme::LIGHT` or `theme::DARK`; the dark palette is the one used since M2, and the light one keeps every text color at 4.5:1 or more on its background (tested). **On a light Windows the preview is now light**; `theme = "dark"` keeps the old look. Dialogs get `DWMWA_USE_IMMERSIVE_DARK_MODE` (20, then 19 for older Windows 10) and their list views `SetWindowTheme(L"DarkMode_Explorer")` with dark colors, from `dlg::set_icons`, which every template dialog calls. The search box (an edit control) is darkened with `WM_CTLCOLOREDIT`. Other controls, menus, message boxes and the About task dialog stay light: the calls that would darken them (`SetPreferredAppMode`, `AllowDarkModeForWindow`) aren't documented. The exe now imports `dwmapi.dll` and `uxtheme.dll`, which joined the allowlist in `check-imports.ps1` and the README.
    - **Screen readers:** each popup window answers `WM_GETOBJECT` (`UiaRootObjectId`) with a minimal `IRawElementProviderSimple` (`#[implement]`, which needs `windows-core` as a direct dependency; it was already in the build) whose name is the text shown, and each new text raises `UiaRaiseNotificationEvent` (`NotificationProcessing_ImportantMostRecent`, so quick V presses say only the newest). The lines are joined with ". " and the " · " separators read as commas, at most 1,000 characters. **`UIAutomationCore.dll` is loaded at run time** (`LoadLibraryExW` from System32, four functions), only once `SPI_GETSCREENREADER` says a screen reader runs or a client asks a popup for its provider, and only then if `UiaClientsAreListening`. It cost 9.5 KB, well under the 40 KB the outline allowed.
    - **The footer** reads "Copied in notepad.exe, 5 minutes ago" ("Copied just now" without a program), under paste mode's clips and search matches, not under questions or the Cancel and Delete views.
    - **Maintenance** is a submenu after Delete all clips. **Compact** runs `VACUUM` and a checkpoint on the worker, and the note gives the size before and after (the database and its `-wal`). **Back up...** offers `Documents\clipjump-rs-backup-<date>.db` in Windows' Save dialog (`IFileSaveDialog`, through COM, so no `comdlg32` import) and runs `VACUUM INTO` on the worker; a file you chose to replace is deleted first, since `VACUUM INTO` wants none. **Restore...** opens a file (`IFileOpenDialog`), refuses the database in use, and checks the file on a read-only connection: our tables, a schema version this build knows, `PRAGMA quick_check`. It asks with the counts of clips, channels and history entries, then copies it with `VACUUM INTO` (so a `-wal` beside it counts) to `clipjump-rs.db.restore`, starts a new copy with `--after <pid>` (through File Explorer with UI access, as `launch` does) and exits. The new copy waits up to 10 s for the old one, and before opening the database renames it (and its `-wal`) to `clipjump-rs.db.before-restore`, replacing an older one, and the staged copy into its place; a note says so. If the swap fails, the old database stays and the note says why. Back up and Restore need SQLite 3.27; an older `winsqlite3.dll` gets a message instead.
    - The settings file isn't in a backup or restored.
    - The exe grew by 38 KB, to 1,073.0 KB.
26. **Password managers in the browser and preview colors in 0.11.0** (decided 2026-12-21; change any of them if daily use says otherwise).
    - **A browser extension can't mark its copies as private:** it copies through the web clipboard API, which can't add the markers, so Bitwarden's extension copies look like any text from `chrome.exe`. `chrome.exe` in `ignore_apps` or `sensitive_apps` would hit every copy made in the browser.
    - **`sensitive_titles`**, parts of window titles matched without regard to case against the window in front, cover Bitwarden's pop-out window and web vault. A match makes the copy sensitive (deleted after `sensitive_minutes`, never in the history) rather than unrecorded, the user's choice. Entries are trimmed; an empty one is refused, since it would match every window. **The titles are never logged**, only their number, as they may say what they hide.
    - **The toolbar popup has no title** (found with a probe of the foreground window): it is a `Chrome_WidgetWin_1` window owned by the browser window. **`sensitive_browser_popups`** (off by default) matches exactly that: an exe from a fixed list (`chrome.exe`, `msedge.exe`, `brave.exe`, `vivaldi.exe`, `opera.exe`), that class, no title, an owner. Electron apps share the class but not the exe; titled dialogs and browser windows have titles. Every extension's popup counts, which the setting's text says. Firefox isn't covered.
    - **`preview_theme`** ("same" by default, then "system", "light" or "dark") sets the popups' palette (the preview, the notes, the search box) apart from `theme`, which now sets only the title bars and lists. `theme::refresh` resolves both from one reading of `AppsUseLightTheme`. Both apply when the settings are saved, without a restart, so the Appearance dialog says so instead of asking for one.
    - The Privacy dialog grew to hold the titles box and the popup checkbox; the Appearance dialog has a "Preview colors" list under "Colors".
