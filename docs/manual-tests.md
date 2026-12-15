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

## M1: capture text and persist

Exit the original Clipjump first, or it will record these test copies too. Start from an empty data folder:

```bat
:: cmd
clipjump-rs.exe --data %TEMP%\cjrs-m1 --debug
```
```powershell
# PowerShell
.\clipjump-rs.exe --data $env:TEMP\cjrs-m1 --debug
```

| # | Step | Expected |
|---|---|---|
| 1 | Hover over the tray icon. | "Clipjump Rust {Default} — 0 clips". |
| 2 | In Notepad, type and copy three different lines, one at a time (Ctrl+C). | After each copy a dark note "Transferred to Clipjump Rust {Default}" appears below-right of the mouse for about half a second, without taking focus (the caret keeps blinking in Notepad). The tooltip then says 3 clips. |
| 3 | Copy the third line again. | No note; still 3 clips. |
| 4 | Copy the first line again. | A note; 4 clips (only a repeat of the *newest* clip is skipped). |
| 5 | Copy a password from KeePass (or KeePassXC). | No note; the count doesn't change. The log says `skipped (Excluded)`. |
| 6 | In Explorer, copy a file; in Paint, copy a selection. | No note, no new clip (images and files come in M3). The log says `skipped (Unsupported)`. |
| 7 | Move the mouse to the right or bottom edge of a screen and copy something. | The note flips to stay on that screen. On a monitor with a different scale (150 %), its text is sharp and the same physical size. |
| 8 | While it runs, list the clips with the `--list` command below this table. | A table of the clips, newest first: number, id, date and time, `text`, size, source exe (`notepad.exe`). No clip text is shown. |
| 9 | Exit from the tray menu and start it again with the same `--data`. | The tooltip shows the same count. `--list` shows the same clips. |
| 10 | Start the original Clipjump alongside, copy something, then hold Ctrl, tap V twice to browse its clips, and release Ctrl (it pastes). | Clipjump Rust records your copy once; Clipjump's own clipboard writes while browsing are not recorded (log: `IgnoredApp`). |
| 11 | `data\clipjump-rs.log` | Lines like `capture seq 123: clip 4 text 24 B from notepad.exe`. Clip contents never appear in the log. |

The `--list` command for step 8 (use the same `--data` folder as at the start):

```bat
:: cmd: start /wait makes cmd wait for the output
start /wait clipjump-rs.exe --data %TEMP%\cjrs-m1 --list
```
```powershell
# PowerShell: the pipe makes PowerShell wait for the output
.\clipjump-rs.exe --data $env:TEMP\cjrs-m1 --list | Out-Host
```
