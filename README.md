# Clipjump Rust

Clipjump Rust is an unofficial Rust port of Clipjump by Avi Aryan (https://github.com/aviaryan/Clipjump, http://clipjump.sourceforge.net). Not affiliated with or endorsed by the original author.

It is a clipboard manager for Windows 10 and 11: every copy is kept, and holding Ctrl while tapping V lets you pick which one to paste. It ships as one small exe with no installer and no runtime dependencies.

> **Status: pre-alpha (milestone M4).** Text, formatted text, images and files you copy are recorded and kept across restarts, and paste mode (hold Ctrl, tap V to pick a clip) pastes any of them. Settings, a Settings dialog and the tray menu are in place; once their manual checks pass, this becomes version 0.1. See [PLAN.md](PLAN.md) for the design and roadmap, and [CHANGELOG.md](CHANGELOG.md) for what changed in each milestone.

## What it does so far

- Every copy is stored in a database, and a short "Transferred to Clipjump Rust {Default}" note appears by the mouse. The tray tooltip shows how many clips there are.
  - **Text** keeps its formatting: the HTML and RTF versions that Word, browsers and mail programs offer are stored with it.
  - **Images** are stored as PNG. Pasting offers the PNG and a plain bitmap, so Paint and other older programs can paste them too.
  - **Files and folders** copied in Explorer are stored as a list of paths. Pasting one of these clips always copies the files, even if they were cut, so an older clip never moves files.
  - Text copied together with a picture of it (cells from Excel) is recorded as text only.
- Copying the same thing as the newest clip again doesn't add a second copy. For text, only the words count: copying them again with other formatting updates the newest clip's formatting instead.
- Copies that the source app marks as private are not recorded. Password managers such as KeePass mark passwords this way (`ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, or `CanIncludeInClipboardHistory` = 0). An app that doesn't set these markers can't be told apart from any other copy.
- **Paste mode.** Hold Ctrl and tap V: a preview by the mouse shows the newest clip: its text, a picture of an image, or the names of the files. Tap V again for older clips, C for newer ones (both wrap around), A for the newest, 1-9 to jump that many clips (`-` flips the direction). Release Ctrl to paste the clip shown. A quick Ctrl+V tap pastes as usual.
  - X switches to Cancel (release Ctrl to close without pasting); X again switches to Delete (release Ctrl to delete the clip shown).
  - Holding Shift when you release Ctrl pastes the clip and then deletes it.
  - The next paste mode starts on the clip you pasted last, until you copy something new.
  - If the clipboard holds something that wasn't recorded (a password from a password manager, an unusual format), paste mode starts on an extra "Clipboard" entry that pastes it unchanged. Its contents are not shown.
  - Ctrl+Shift+V and AltGr+V are left alone, and so is Ctrl+V in programs running as administrator, where Windows doesn't let Clipjump Rust paste (planned for M9).
- Clipboard changes made by the original Clipjump (`Clipjump.exe`, `Clipjump_x64.exe`) are ignored, so running both doesn't copy its paste-mode browsing into this history. Other programs can be added to that list (`ignore_apps`).
- **Tray menu:** Settings, Edit settings file, Reload settings, Open data folder, Run at startup, Disable, About and Exit. Disable stops recording and leaves Ctrl+V alone, and the icon turns grey, until you choose it again.

## Settings

Settings are in `clipjump-rs.toml`, next to the data (see below). The first start writes it with a comment explaining every setting. Change them in the Settings dialog (tray menu), or edit the file: Clipjump Rust reloads it a few seconds after you save it. If a value is wrong, a note by the mouse names the line and the settings in effect stay. Saving from the dialog keeps your comments.

| Setting | Default | Meaning |
|---|---|---|
| `[capture]` `max_clips` | `0` | The most clips to keep; the oldest are deleted first. 0 = no limit. |
| `store_duplicates` | `false` | Record a copy that is identical to the newest clip. |
| `copy_toast` | `true` | Show "Transferred to Clipjump Rust" after each copy. |
| `copy_beep` | `false` | Play a short tone (1500 Hz, 150 ms, as in the original) after each copy. It plays even when Windows has no sound scheme. |
| `ignore_apps` | the original Clipjump | Programs whose copies are never recorded, by exe name, such as `"KeePass.exe"`. |
| `[paste_mode]` `trigger` | `"Ctrl+V"` | Ctrl and the key that opens paste mode: a letter, a digit, F1–F24 or Insert, but not C, X, A or 1–9. With another key, Ctrl+V pastes as usual. |
| `preserve_position` | `true` | Start on the clip pasted last, until something new is copied. |
| `preview_anchor` | `"mouse"` | Where the preview appears: `"mouse"`, `"caret"` (below the text cursor, or by the mouse where there is none) or `"fixed"` (at `preview_x`, `preview_y`, in screen pixels). |
| `preview_delay_ms` | `0` | Milliseconds to wait before showing the preview. |
| `[startup]` `run_at_login` | `false` | Start Clipjump Rust when you log on to Windows (the tray menu's Run at startup). |

## Running

Put `clipjump-rs.exe` in any folder and run it. An icon appears in the notification area; right-click it for the menu.

| Option | Effect |
|---|---|
| `--debug` | Write a log to `data\clipjump-rs.log`. |
| `--data <folder>` | Keep settings and data in `<folder>` instead of the default location. |
| `--list` | Print the stored clips' number, date, kind, size and source app (never their contents), then exit. Works while the app is running. |

`--list` prints to the console it was started from. Windows doesn't wait for a GUI program, so in cmd use `start /wait clipjump-rs --list`, and in PowerShell pipe it: `.\clipjump-rs --list | Out-Host`.

**Where data goes.** If the exe's folder is writable, or already contains `clipjump-rs.toml`, settings and data are kept next to the exe (portable mode): clips in `data\clipjump-rs.db`. Otherwise they go to `%APPDATA%\clipjump-rs\`. About > "Show file locations" tells you which one is in use.

Only one instance runs per Windows session; starting it again tells you it is already running.

## Building

Requirements: Rust stable (`x86_64-pc-windows-msvc`) and the Visual Studio 2022 Build Tools with the C++ workload and a Windows 11 SDK.

```
cargo build --release
cargo test
cargo test --features bundled-sqlite   # the same tests on compiled-in SQLite
```

Clipboard tests that overwrite the real clipboard are `#[ignore]`d. Run them on demand with `cargo test -- --ignored --test-threads=1 clipboard`. They save and restore the clipboard text, but anything else recording the clipboard (Windows clipboard history, another clipboard manager) will see the test strings.

The `bundled-sqlite` feature compiles SQLite into the exe instead of using Windows' `winsqlite3.dll`.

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
| M1 with `--features bundled-sqlite` | 1,470.5 KB (1,505,792 B) |
| Probe baseline: an empty program with std and the static CRT | 201.0 KB (205,824 B) |
| Probe + SQLite through Windows' `winsqlite3.dll` (`LoadLibraryExW`, a 20-function table, a small insert/select workload) | +12.0 KB |
| Probe + the same workload on bundled SQLite (`libsqlite3-sys` 0.41, SQLite 3.55.0) | +1,098 KB |

So the default build uses the system `winsqlite3.dll` (3.53.4 on Windows 11 24H2) and the bundled engine is an opt-in fallback (`bundled-sqlite` feature, from M1). Most of the baseline is the Rust standard library and the static C runtime.

The release exe imports only system DLLs: `kernel32`, `user32`, `gdi32`, `advapi32`, `shell32`, `comctl32`, `wtsapi32`, `ntdll`, `ole32`, `oleaut32`, `windowscodecs` (WIC, for images), `oleacc` (the text cursor position), `bcryptprimitives` (random seeds for the standard library's hash maps) and the `api-ms-win-core-synch` and `api-ms-win-shcore-scaling` API sets (checked with `dumpbin /dependents` at M4). `winsqlite3.dll` is loaded at runtime from System32.

## License

Apache License 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). Clipjump Rust is a clean-room reimplementation and contains no code, text or assets from Clipjump or Clipjump-plus.
