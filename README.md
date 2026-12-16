# Clipjump Rust

Clipjump Rust is an unofficial Rust port of Clipjump by Avi Aryan (https://github.com/aviaryan/Clipjump, http://clipjump.sourceforge.net). Not affiliated with or endorsed by the original author.

It is a clipboard manager for Windows 10 and 11: every copy is kept, and holding Ctrl while tapping V lets you pick which one to paste. It ships as one small exe with no installer and no runtime dependencies. An optional installed copy also works in programs running as administrator.

> **Status: version 0.5.0 (milestones M0–M8), with M9 built and being checked.** Text, formatted text, images and files you copy are recorded and kept across restarts, and paste mode (hold Ctrl, tap V to pick a clip) pastes any of them, as copied or in a paste format. Clips can be fixed in place, tagged, moved to the top, exported and pasted several at a time, and kept apart in channels. Action Mode (Ctrl+Shift+A) switches channels and has PitSwap and one-time stop. F in paste mode searches every channel, and the History window keeps every copy of the last 30 days to search and paste again. M8 adds editing clips in Notepad or Paint, hold clip, copying paths and file contents from File Explorer, an ignore-list window and the Channel Organizer. M9 adds an optional installed copy, signed on your own computer, where paste mode also works in programs running as administrator. A settings file, a Settings dialog and the tray menu control it. See [PLAN.md](PLAN.md) for the design and roadmap, and [CHANGELOG.md](CHANGELOG.md) for what changed in each milestone.

## What it does so far

- Every copy is stored in a database, and a short "Transferred to Clipjump Rust {Default}" note appears by the mouse. The tray tooltip shows how many clips there are.
  - **Text** keeps its formatting: the HTML and RTF versions that Word, browsers and mail programs offer are stored with it.
  - **Images** are stored as PNG. Pasting offers the PNG and a plain bitmap, so Paint and other older programs can paste them too.
  - **Files and folders** copied in Explorer are stored as a list of paths. Pasting one of these clips always copies the files, even if they were cut, so an older clip never moves files.
  - Text copied together with a picture of it (cells from Excel) is recorded as text only.
- Copying the same thing as the newest clip again doesn't add a second copy. For text, only the words count: copying them again with other formatting updates the newest clip's formatting instead.
- Copies that the source app marks as private are not recorded. Password managers such as KeePass mark passwords this way (`ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, or `CanIncludeInClipboardHistory` = 0). An app that doesn't set these markers can't be told apart from any other copy.
- **Paste mode.** Hold Ctrl and tap V: a preview by the mouse shows the newest clip: its text, a picture of an image, or the names of the files. Tap V again for older clips, C for newer ones (both wrap around), A for the newest, 1-9 to jump that many clips (`-` flips the direction). Release Ctrl to paste the clip shown. A quick Ctrl+V tap pastes as usual.
  - X switches to Cancel (release Ctrl to close without pasting); X again switches to Delete (release Ctrl to delete the clip shown), then Move and Copy (release Ctrl to choose another channel), then Delete all (asks first).
  - Holding Shift when you release Ctrl pastes the clip and then deletes it.
  - The next paste mode starts on the clip you pasted last, until you copy something new.
  - If the clipboard holds something that wasn't recorded (a password from a password manager, an unusual format), paste mode starts on an extra "Clipboard" entry that pastes it unchanged. Its contents are not shown.
  - **Paste formats:** Z changes the format the clip is pasted in, and the preview shows the result. By default Z steps through Common Formats, Trim formatting and Sentence case (`cycle_formats`). Common Formats opens a window when you release Ctrl, where you choose any format, see and edit the result, and chain formats. The formats are Trim formatting, Trim white space, Sentence case, lowercase, UPPERCASE, Numbered list, HTML list, BBCode list, DeHTML, UnHTML and Regex replace. They change text clips only, and a formatted paste is plain text. The format lasts until you change it, or goes back to a default after each paste (`default_format`, `revert_format`).
  - Space fixes the clip at its position: new copies go around it. Q moves the clip to the top. T tags it. S puts it on the clipboard without pasting. E exports it to `Documents\Clipjump Rust export N.txt` (`.png` for an image). Enter pastes it and keeps paste mode open, to paste several clips in a row. F1 lists the keys.
  - **H edits the clip** in Notepad, or an image clip in Paint (`text_editor`, `image_editor`). Each time you save the file the clip changes, keeping its place, fixed mark and tags. Edited text is plain text. Clips of copied files can't be edited.
  - Up and Down switch to the next and previous channel.
  - **F searches** the clips and tags of every channel: a search box opens where the preview was, and the preview shows the newest match. Every word typed must be in the clip, in any order and case. Up and Down go to older and newer matches, Enter pastes the match, Ctrl+Enter pastes it and keeps searching, Ctrl+F goes back to paste mode on the match, Esc cancels.
  - Ctrl+Shift+V and AltGr+V are left alone. So is Ctrl+V in programs running as administrator, where Windows doesn't let the portable exe paste; the installed copy works there (see [Programs running as administrator](#programs-running-as-administrator)).
- **The ignore list:** copies aren't recorded when the program that made them, or the window in front, is on it, and Ctrl+V there pastes as usual. It holds programs (`ignore_apps`) and window classes (`ignore_classes`). Its window (Action Mode L, or "Programs to ignore..." in Settings) can pick a window you click. The original Clipjump (`Clipjump.exe`, `Clipjump_x64.exe`) is on the list from the start, so running both doesn't copy its paste-mode browsing into this history.
- **Win shortcuts** (`win_shortcuts`, off by default, as the original's option): Win+C and Win+X copy and record; Ctrl+C and Ctrl+X copy without recording.
- **Channels** keep clips apart: copies go to the active channel, and paste mode opens on it. Channel 0 is "Default"; only it is limited by `max_clips`. A channel whose name starts with `_` is protected: each copy beeps and asks first (Y records it there, N or Esc doesn't, Insert records it in channel 0).
- **Action Mode** (Ctrl+Shift+A, or the tray menu) is a menu of one-key commands: 0–9 switch channels (the number after the last makes a new channel), P is PitSwap (to the channel named `pit` and back), T is one-time stop (the next copy isn't recorded), D disables or enables, R renames the active channel, E opens Settings, H the History window, O the Channel Organizer, L the ignore list, F2 lists the paste-mode keys and Esc closes it. Its key works even while Clipjump Rust is disabled. PitSwap, one-time stop and the tools below can have keys of their own (`[hotkeys]`).
  - **B holds a clip:** it copies what is selected without recording it and shows it. Ctrl+V pastes it as usual, Insert records it in the active channel, F2 opens Common Formats on it, Esc closes.
  - **C, X and F copy from File Explorer** (or the desktop): C the paths of the selected files (a line each), X the path of the open folder, F the contents of the one selected file (an image file as an image, any other file as text).
- **Channel Organizer** (Action Mode O, the tray menu): the channels on the left, the selected channel's clips on the right in paste-mode order. Add, rename, delete, reorder and activate channels; preview, paste, edit, reorder, move, copy and delete clips. Right-click for menus; the status line lists the keys.
- **History.** Every recorded copy also goes into a history, kept for 30 days (`keep_days`); copies to the `pit` channel are never kept there. The History window (tray menu, Action Mode H, or a key of its own) lists them newest first with when they were copied, their size and the program they came from, and filters the list as you type. Space or a middle-click pastes the entry into the window you were in before, Enter or a double-click previews it (whole text with a Find box, or the picture), Ctrl+C copies it, Alt+C holds it, Ctrl+H edits it, Ctrl+E exports it, Del deletes it; selecting several and pasting joins their text. Column headers sort. Images are kept only with `store_images`.
- **Tray menu:** Action Mode, History, Channel Organizer, Settings, Open data folder, Run at startup, Incognito, Disable, About and Exit. Disable stops recording and leaves Ctrl+V alone, and the icon turns grey, until you choose it again. Incognito keeps recording clips but adds nothing to the history, until you choose it again or exit.

## Settings

Settings are in `clipjump-rs.toml`, next to the data (see below). The first start writes it with a comment explaining every setting. Every setting is in the Settings dialog (tray menu). You can also edit the file: Clipjump Rust reloads it a few seconds after you save it. If a value is wrong, a note by the mouse names the line and the settings in effect stay. Saving from the dialog keeps your comments.

| Setting | Default | Meaning |
|---|---|---|
| `[capture]` `max_clips` | `0` | The most clips to keep; the oldest are deleted first. 0 = no limit. |
| `store_duplicates` | `false` | Record a copy that is identical to the newest clip. |
| `copy_toast` | `true` | Show "Transferred to Clipjump Rust" after each copy. |
| `copy_beep` | `false` | Play a short tone (1500 Hz, 150 ms, as in the original) after each copy. It plays even when Windows has no sound scheme. |
| `ignore_apps` | the original Clipjump | Programs whose copies are never recorded, by exe name, such as `"KeePass.exe"`: the program that copies, or the one in front. Ctrl+V pastes as usual in them. |
| `ignore_classes` | `[]` | The same for windows of these classes, such as `"Notepad"`. |
| `win_shortcuts` | `false` | Win+C and Win+X copy and record; Ctrl+C and Ctrl+X copy without recording. Win+C and Win+X then no longer reach Windows. |
| `[paste_mode]` `trigger` | `"Ctrl+V"` | Ctrl and the key that opens paste mode: a letter, a digit, F1–F24 or Insert, but not a paste-mode key (C, X, A, Z, Q, S, E, T, F, H, F1, 1–9). With another key, Ctrl+V pastes as usual. |
| `preserve_position` | `true` | Start on the clip pasted last, until something new is copied. |
| `preview_anchor` | `"mouse"` | Where the preview appears: `"mouse"`, `"caret"` (below the text cursor, or by the mouse where there is none) or `"fixed"` (at `preview_x`, `preview_y`, in screen pixels). |
| `preview_delay_ms` | `0` | Milliseconds to wait before showing the preview. |
| `default_format` | `"none"` | The paste format paste mode starts with: `"none"` (paste as copied) or a format name such as `"sentence_case"`. |
| `revert_format` | `false` | Go back to `default_format` after each paste. Otherwise a format chosen with Z lasts until you change it. |
| `cycle_formats` | `["common", "trim_formatting", "sentence_case"]` | The formats Z steps through after "none" ("Formats for Z..." in the Settings dialog). The names: `common`, `trim_formatting`, `trim_whitespace`, `sentence_case`, `lowercase`, `uppercase`, `numbered_list`, `html_list`, `bbcode_list`, `dehtml`, `unhtml`. Regex replace is only in Common Formats, because it needs a search text. |
| `[hotkeys]` `action_mode` | `"Ctrl+Shift+A"` | The key that opens Action Mode in any program. Hotkeys are Ctrl, Alt, Shift or Win (at least one of Ctrl, Alt and Win) and a letter, a digit, F1–F24 or Insert; `""` means none. They can't be Ctrl+C, Ctrl+X or the trigger, nor Win+C or Win+X with `win_shortcuts`. A key that another program has (the original Clipjump has Ctrl+Shift+A) gives a note. |
| `pitswap` | `""` | A key for PitSwap, such as `"Ctrl+Alt+P"`. |
| `one_time_stop` | `""` | A key for one-time stop. |
| `history` | `""` | A key for the History window. |
| `organizer` | `""` | A key for the Channel Organizer. |
| `hold_clip` | `""` | A key for hold clip. |
| `copy_file_path` | `""` | A key that copies the paths of the files selected in File Explorer. |
| `copy_folder_path` | `""` | A key that copies the path of the folder open in File Explorer. |
| `copy_file_data` | `""` | A key that copies the contents of the file selected in File Explorer. |
| `[history]` `keep_days` | `30` | Days to keep each copy in the history. 0 = no history: nothing is added, and what is there is deleted. |
| `store_images` | `false` | Keep copied images in the history too, at preview size (up to 960 × 720). |
| `close_after_paste` | `true` | Close the History window after pasting from it. |
| `[edit]` `text_editor` | `"notepad.exe"` | The program H opens a text clip in: a program name or a full path. |
| `image_editor` | `"mspaint.exe"` | The program H opens an image clip in. |
| `[startup]` `run_at_login` | `false` | Start Clipjump Rust when you log on to Windows (the tray menu's Run at startup). |

## Running

Put `clipjump-rs.exe` in any folder and run it. An icon appears in the notification area; right-click it for the menu.

| Option | Effect |
|---|---|
| `--debug` | Write a log to `data\clipjump-rs.log`. |
| `--data <folder>` | Keep settings and data in `<folder>` instead of the default location. |
| `--list` | Print each channel's clips: their number, date, kind, size, source app, whether they are fixed and their tags (never their contents), and the number of history entries and their size, then exit. Works while the app is running. |

`--list` prints to the console it was started from. Windows doesn't wait for a GUI program, so in cmd use `start /wait clipjump-rs --list`, and in PowerShell pipe it: `.\clipjump-rs --list | Out-Host`.

**Where data goes.** If the exe's folder is writable, or already contains `clipjump-rs.toml`, settings and data are kept next to the exe (portable mode): clips and history in `data\clipjump-rs.db`. Otherwise they go to `%APPDATA%\clipjump-rs\`, as they always do for the installed copy. About > "Show details" tells you which one is in use.

Only one instance runs per Windows session; starting it again tells you it is already running.

## Programs running as administrator

Windows keeps a program that isn't running as administrator away from the windows of one that is: it hides their keys and drops the keys it sends them. So in such a window (Notepad started with "Run as administrator", an elevated terminal) the portable exe leaves Ctrl+V alone and it pastes as usual, without paste mode.

The **installed copy** works there too. It is the same program, built with UI access (`uiAccess="true"` in its manifest), which Windows grants only to an exe that is signed with a certificate the computer trusts and that sits in a folder only administrators can change. Running Clipjump Rust itself as administrator would also work, but then it can't start at logon without a prompt, and where Windows asks for a separate administrator account it would run as that account.

To make one, in a PowerShell window in this folder:

1. As yourself: `powershell -ExecutionPolicy Bypass -File tools\uiaccess\build.ps1`. It makes a code-signing certificate in your own certificate store the first time (`CN=Clipjump Rust local code signing`, valid 10 years, its private key not exportable), builds the exe with the `uiaccess` feature and signs it. The result is in `target\uiaccess`: `clipjump-rs.exe` and `clipjump-rs-signing.cer`, the certificate without its key.
2. As administrator (PowerShell started with "Run as administrator"): `powershell -ExecutionPolicy Bypass -File tools\uiaccess\install.ps1`. It checks the exe and the certificate, adds the certificate to the computer's trusted root certificates, copies the exe to `C:\Program Files\Clipjump Rust` and adds Clipjump Rust to the Start menu. Run it again after each new build.
3. Exit the portable copy and start Clipjump Rust from the Start menu. Turn on Run at startup in its tray menu if you want it at logon. About > "Show details" says "paste mode works there (installed copy, UI access)".

Things to know:
- **Check first that your organization allows** adding a certificate to the trusted roots. Anything signed with that certificate's key is trusted on this computer; the key stays in your certificate store, where programs running as you can use it.
- The installed copy keeps its settings and clips in `%APPDATA%\clipjump-rs\`, never next to the exe. To take the portable copy's along, copy its `clipjump-rs.toml` and `data` folder there while neither copy runs.
- Windows checks the installed copy each time it starts, so start it from the Start menu, Run at startup, cmd or `Start-Process`; PowerShell's `&` can't start it (it says the operation requires elevation). To list its clips, use the portable exe on its data: `clipjump-rs.exe --list --data %APPDATA%\clipjump-rs`.
- The programs it starts (the clip editor, the data folder, links in About) are started by File Explorer, as from the Start menu, so they don't get its UI access. File Explorer must be running for that.
- `tools\uiaccess\uninstall.ps1`, as administrator, removes the installed copy, the Start menu entry and the trust in the certificate (`-KeepCertificate` keeps the trust). Turn off Run at startup first. Your data and the certificate in your own store stay; the script's help says how to delete the certificate.

## Building

Requirements: Rust stable (`x86_64-pc-windows-msvc`) and the Visual Studio 2022 Build Tools with the C++ workload and a Windows 11 SDK.

```
cargo build --release
cargo test
cargo test --features bundled-sqlite   # the same tests on compiled-in SQLite
```

Clipboard tests that overwrite the real clipboard are `#[ignore]`d. Run them on demand with `cargo test -- --ignored --test-threads=1 clipboard`. They save and restore the clipboard text, but anything else recording the clipboard (Windows clipboard history, another clipboard manager) will see the test strings.

The `bundled-sqlite` feature compiles SQLite into the exe instead of using Windows' `winsqlite3.dll`. The `uiaccess` feature builds the installed copy (see [Programs running as administrator](#programs-running-as-administrator)); Windows won't start that exe outside Program Files, so build it with `tools\uiaccess\build.ps1`, which uses its own target folder and leaves `target\release` alone.

The release exe is `target\release\clipjump-rs.exe`. The C runtime is linked statically (`.cargo/config.toml`), so no VC++ redistributable is needed.

The icon is drawn by `tools\make-icon.ps1` (System.Drawing); rerun it to regenerate `res\clipjump-rs.ico`. Manual checks per milestone are in [docs/manual-tests.md](docs/manual-tests.md).

## Size

Measured at M0 (2026-12-14) with Rust 1.100.1, MSVC 14.44 (VS 2022 Build Tools), `windows` 0.101, and the release profile in `Cargo.toml`: `opt-level="z"`, LTO, one codegen unit, `panic="abort"`, stripped, static CRT.

| Build | Size |
|---|---|
| `clipjump-rs.exe` at M0 (tray, About, single instance, portable paths, log; includes the 15 KB icon) | **272.5 KB** (279,040 B) |
| `clipjump-rs.exe` at M1 (adds capture, worker thread, SQLite store, toast, `--list`) | **384.0 KB** (393,216 B) |
| `clipjump-rs.exe` at M2 (adds the keyboard hook, paste mode and its preview) | **412.5 KB** (422,400 B) |
| `clipjump-rs.exe` at M3 (adds images through WIC, files and rich text) | **436.0 KB** (446,464 B) |
| `clipjump-rs.exe` at M4 (adds the settings file through `toml_edit`, the Settings dialog and the tray menu) | **646.0 KB** (661,504 B) |
| `clipjump-rs.exe` at M5 (adds the paste formats with `regex-lite`, the Common Formats and Tags windows, fixed clips, multi-paste and export) | **752.0 KB** (770,048 B) |
| `clipjump-rs.exe` at M6 (adds channels, the channel and rename windows, Action Mode, PitSwap, one-time stop and global hotkeys) | **796.0 KB** (815,104 B) |
| `clipjump-rs.exe` at M7 (adds the history, the History and preview windows, search-paste mode and incognito) | **854.0 KB** (874,496 B) |
| `clipjump-rs.exe` at M8 (adds editing clips, hold clip, copying from File Explorer, the ignore-list window, the Channel Organizer and Win shortcuts) | **940.0 KB** (962,560 B) |
| `clipjump-rs.exe` at M9 (adds starting programs through File Explorer for the installed copy) | **944.0 KB** (966,656 B) |
| M9 with `--features uiaccess`, signed | 945.3 KB (968,024 B) |
| M1 with `--features bundled-sqlite` | 1,470.5 KB (1,505,792 B) |
| Probe baseline: an empty program with std and the static CRT | 201.0 KB (205,824 B) |
| Probe + SQLite through Windows' `winsqlite3.dll` (`LoadLibraryExW`, a 20-function table, a small insert/select workload) | +12.0 KB |
| Probe + the same workload on bundled SQLite (`libsqlite3-sys` 0.41, SQLite 3.55.0) | +1,098 KB |

So the default build uses the system `winsqlite3.dll` (3.53.4 on Windows 11 24H2) and the bundled engine is an opt-in fallback (`bundled-sqlite` feature, from M1). Most of the baseline is the Rust standard library and the static C runtime.

The release exe imports only system DLLs: `kernel32`, `user32`, `gdi32`, `advapi32`, `shell32`, `comctl32`, `wtsapi32`, `ntdll`, `ole32`, `oleaut32`, `combase` (freeing the Documents folder path for export), `windowscodecs` (WIC, for images), `oleacc` (the text cursor position), `bcryptprimitives` (random seeds for the standard library's hash maps) and the `api-ms-win-core-synch` and `api-ms-win-shcore-scaling` API sets (checked with `dumpbin /dependents` at M6). `winsqlite3.dll` is loaded at runtime from System32.

## License

Apache License 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). Clipjump Rust is a clean-room reimplementation and contains no code, text or assets from Clipjump or Clipjump-plus.
