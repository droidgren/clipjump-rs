# Manual tests

Run the section for the milestone before calling it done. Each step lists what you should see.
Build first: `cargo build --release`. The exe is `target\release\clipjump-rs.exe`.

## M0: skeleton

| # | Step | Expected |
|---|---|---|
| 1 | Run `clipjump-rs.exe`. | The teal clipboard icon appears in the notification area (it may be in the overflow flyout). Hovering shows "Clipjump Rust". |
| 2 | Right-click the icon. | A menu with **About Clipjump Rust** (bold) and **Exit**. Clicking elsewhere closes it. |
| 3 | Choose About, or double-click the icon. | A dialog with the version, the "unofficial Rust port of Clipjump by Avi Aryan" sentence, two working links, and "Show file locations" that lists the mode, settings path and data path. Double-clicking again while it is open doesn't open a second one. |
| 4 | Run `clipjump-rs.exe` a second time. | A message "Clipjump Rust is already running." Only one icon in the tray; Task Manager shows one `clipjump-rs.exe`. |
| 5 | Restart Explorer (Task Manager > Windows Explorer > Restart). | The icon comes back within a few seconds. |
| 6 | Exit from the menu. | The icon disappears and the process ends. |
| 7 | Run `clipjump-rs.exe --debug`, open About, exit. | `data\clipjump-rs.log` next to the exe has lines for start, tray icon added, command About, exit. |
| 8 | Copy the exe into a read-only folder (or a folder without write permission) and run it. | About > file locations shows "per-user (%APPDATA%)" and `%APPDATA%\clipjump-rs\...`. |
| 9 | Run `clipjump-rs.exe --data %TEMP%\cjrs-test --debug`. | About shows "set by --data" and that folder; the log is in `%TEMP%\cjrs-test\data\`. |
| 10 | Run `clipjump-rs.exe --bogus`. | An error box with the usage text; no tray icon. |
| 11 | Explorer > right-click the exe > Properties > Details. | File description, version, product name and copyright are filled in. |
| 12 | Developer prompt: `dumpbin /dependents target\release\clipjump-rs.exe`. | Only system DLLs (KERNEL32, USER32, SHELL32, COMCTL32, ...). No `VCRUNTIME*.dll`, no `api-ms-win-crt-*`. |
| 13 | Windows Sandbox (needs the optional feature): open `tools\sandbox\clipjump-rs.wsb`. | The exe starts in a clean Windows without the VC++ redistributable and the tray icon appears. The mapped folder is read-only, so About shows the %APPDATA% fallback. |
