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
| 13 | Windows Sandbox (needs the optional feature): open `tools\sandbox\clipjump-rs.wsb`. If Sandbox says "access denied", the mapped folder isn't readable by SYSTEM (see the note in the `.wsb` file). | The exe starts in a clean Windows without the VC++ redistributable and the tray icon appears. The mapped folder is read-only, so About shows the %APPDATA% fallback. |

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

## M2: paste mode, text

Exit the original Clipjump first: both use Ctrl+V. Start from an empty data folder, then copy five numbered lines from Notepad one at a time (`one`, `two`, `three`, `four`, `five`), so `five` is the newest clip:

```bat
:: cmd
clipjump-rs.exe --data %TEMP%\cjrs-m2 --debug
```
```powershell
# PowerShell
.\clipjump-rs.exe --data $env:TEMP\cjrs-m2 --debug
```

"Hold Ctrl, V, V" means: press Ctrl, tap V, tap V again, keep Ctrl down. The first V opens paste mode on the clip it starts at; each further V moves one clip older.

| # | Step | Expected |
|---|---|---|
| 1 | In a second Notepad window, tap Ctrl+V. | `five` is pasted, as a normal paste. A dark preview flashes by the mouse. |
| 2 | Hold Ctrl, V. Look at the preview, then release Ctrl. | The preview shows **{Default} Clip 1 of 5** in blue and the text `five` below it, without taking focus (the caret keeps blinking). On release, `five` is pasted. |
| 3 | Hold Ctrl, V, V, V; release. | The preview steps through Clip 2 and Clip 3; `three` (the 3rd-newest) is pasted. |
| 4 | Tap Ctrl+V. | `three` is pasted again: the next paste mode starts on the last pasted clip (PreserveClipPos). |
| 5 | Hold Ctrl, V, then C three times; release. | C moves one newer each time and wraps from Clip 1 to Clip 5. |
| 6 | Hold Ctrl, V, V, V, V, V, V; release. | After Clip 5 the preview wraps to Clip 1. |
| 7 | Hold Ctrl, V, A; release. | A jumps to Clip 1; `five` is pasted. |
| 8 | Hold Ctrl, V, 3; release. Then hold Ctrl, V, `-`, 1; release. | `3` jumps three clips older (Clip 4, `two`). `-` adds "Number keys jump to newer clips" to the preview, and `1` then moves one newer. |
| 9 | Copy something new, then hold Ctrl, V, X. | The header turns amber: **Cancel · {Default} Clip 1 of 6**, with "Release Ctrl to close without pasting." V and C do nothing now. |
| 10 | Release Ctrl. | Nothing is pasted; a short "Cancelled" note. Ctrl+V tapped afterwards pastes the newest clip, so the clipboard is unchanged. |
| 11 | Hold Ctrl, V, V, X, X. Release. | After the second X the header turns red: **Delete · …**. On release a "Clip deleted" note; the tray tooltip count drops by 1 and `--list` no longer shows that clip. |
| 12 | Hold Ctrl and Shift, V (Shift held from the start). | No paste mode: Ctrl+Shift+V goes to the app unchanged. |
| 13 | Hold Ctrl, V, then also hold Shift; release Ctrl, then Shift. | The clip is pasted as plain Ctrl+V (not Ctrl+Shift+V) and then deleted (pop): the count drops by 1. |
| 14 | Copy a password from KeePass (or KeePassXC), then tap Ctrl+V in a text field. | The password is pasted, not an older clip. Holding Ctrl, V shows **{Default} Clipboard** and "Text that Clipjump Rust didn't record." The password is never shown. V moves on to the recorded clips. |
| 15 | In Paint, copy a selection; tap Ctrl+V back in Paint. | The image is pasted (images aren't recorded until M3; the preview says "An image that …"). |
| 16 | Switch the keyboard layout to Polish (Programmer) or German. Type AltGr+Z (Polish: `ż`) or AltGr+Q (German: `@`), then AltGr+V. | The AltGr characters are typed as usual, and AltGr+V doesn't open paste mode. (AltGr is Ctrl+Right Alt to Windows.) |
| 17 | Start Notepad as administrator; tap Ctrl+V in it. | A normal paste of whatever is on the clipboard; paste mode doesn't open there. Windows hides keys typed into an administrator window from programs that aren't, and blocks their simulated keys (UIPI). Run Clipjump Rust as administrator to use paste mode there. Log: `foreground window is elevated: Ctrl+V passes through`. |
| 18 | Hold Ctrl, V, then (still holding Ctrl) press Alt+Del. On the Ctrl+Alt+Del screen let go of all keys and choose **Lock**, then sign in again. Repeat, choosing **Cancel** instead. | Both times paste mode is gone and nothing was pasted. The log says `paste mode: cancelled (session locked)` or `(Ctrl is up but its release was missed)`. |
| 19 | Exit, and start again with a new data folder (`--data %TEMP%\cjrs-m2-empty`). Empty the clipboard in PowerShell with the command below this table. Hold Ctrl, V. | The preview says **{Default} Clip 0 of 0** and "No clips yet." Release: nothing happens. |
| 20 | `data\clipjump-rs.log` | Lines like `keyboard hook installed`, `paste mode: open on Some(Clip(0)) of 5 clips`, `paste mode: Paste { index: 2, pop: false }`, `clip 4 deleted`. Clip text never appears. |

Emptying the clipboard for step 19:

```powershell
Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Clipboard]::Clear()
```
