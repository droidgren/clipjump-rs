# Manual tests

Run the section for the milestone before calling it done. Each step lists what you should see. Tick a step by changing its `[ ]` to `[x]`; GitHub and VS Code's Markdown preview show the boxes. Untick them all before the next run.
Build first: `cargo build --release`. The exe is `target\release\clipjump-rs.exe`.

## M0: skeleton

- [ ] **1.** Run `clipjump-rs.exe`.\
  **Expected:** The teal clipboard icon appears in the notification area (it may be in the overflow flyout). Hovering shows "Clipjump Rust".
- [ ] **2.** Right-click the icon.\
  **Expected:** A menu with **About Clipjump Rust** (bold) and **Exit**. Clicking elsewhere closes it.
- [ ] **3.** Choose About, or double-click the icon.\
  **Expected:** A dialog with the version, "Clipjump Rust by droidgren" and "Originally made by Avi Aryan in AutoHotkey" with four working links (since M11), "Check for updates...", and "Show details" that lists the build, the mode, settings path and data path, and what happens in programs running as administrator. Double-clicking again while it is open doesn't open a second one.
- [ ] **4.** Run `clipjump-rs.exe` a second time.\
  **Expected:** A message "Clipjump Rust is already running." Only one icon in the tray; Task Manager shows one `clipjump-rs.exe`.
- [ ] **5.** Restart Explorer (Task Manager > Windows Explorer > Restart).\
  **Expected:** The icon comes back within a few seconds.
- [ ] **6.** Exit from the menu.\
  **Expected:** The icon disappears and the process ends.
- [ ] **7.** Run `clipjump-rs.exe --debug`, open About, exit.\
  **Expected:** `data\clipjump-rs.log` next to the exe has lines for start, tray icon added, command About, exit.
- [ ] **8.** Copy the exe into a read-only folder (or a folder without write permission) and run it.\
  **Expected:** About > file locations shows "per-user (%APPDATA%)" and `%APPDATA%\clipjump-rs\...`.
- [ ] **9.** Run `clipjump-rs.exe --data %TEMP%\cjrs-test --debug`.\
  **Expected:** About shows "set by --data" and that folder; the log is in `%TEMP%\cjrs-test\data\`.
- [ ] **10.** Run `clipjump-rs.exe --bogus`.\
  **Expected:** An error box with the usage text; no tray icon.
- [ ] **11.** Explorer > right-click the exe > Properties > Details.\
  **Expected:** File description, version, product name and copyright are filled in.
- [ ] **12.** Developer prompt: `dumpbin /dependents target\release\clipjump-rs.exe`.\
  **Expected:** Only system DLLs (KERNEL32, USER32, SHELL32, COMCTL32, ...). No `VCRUNTIME*.dll`, no `api-ms-win-crt-*`.
- [ ] **13.** Windows Sandbox (needs the optional feature): open `tools\sandbox\clipjump-rs.wsb`. If Sandbox says "access denied", the mapped folder isn't readable by SYSTEM (see the note in the `.wsb` file).\
  **Expected:** The exe starts in a clean Windows without the VC++ redistributable and the tray icon appears. The mapped folder is read-only, so About shows the %APPDATA% fallback.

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

- [ ] **1.** Hover over the tray icon.\
  **Expected:** "Clipjump Rust {Default} — 0 clips".
- [ ] **2.** In Notepad, type and copy three different lines, one at a time (Ctrl+C).\
  **Expected:** After each copy a dark note "Transferred to Clipjump Rust {Default}" appears below-right of the mouse for about half a second, without taking focus (the caret keeps blinking in Notepad). The tooltip then says 3 clips.
- [ ] **3.** Copy the third line again.\
  **Expected:** No note; still 3 clips.
- [ ] **4.** Copy the first line again.\
  **Expected:** A note; 4 clips (only a repeat of the *newest* clip is skipped).
- [ ] **5.** Copy a password from KeePass (or KeePassXC).\
  **Expected:** No note; the count doesn't change. The log says `skipped (Excluded)`.
- [ ] **6.** In Explorer, copy a file; in Paint, copy a selection.\
  **Expected:** No note, no new clip (images and files come in M3). The log says `skipped (Unsupported)`. From M3 on, both are recorded.
- [ ] **7.** Move the mouse to the right or bottom edge of a screen and copy something.\
  **Expected:** The note flips to stay on that screen. On a monitor with a different scale (150 %), its text is sharp and the same physical size.
- [ ] **8.** While it runs, list the clips with the `--list` command below this list.\
  **Expected:** A table of the clips, newest first: number, id, date and time, `text`, size, source exe (`notepad.exe`). No clip text is shown.
- [ ] **9.** Exit from the tray menu and start it again with the same `--data`.\
  **Expected:** The tooltip shows the same count. `--list` shows the same clips.
- [ ] **10.** Start the original Clipjump alongside, copy something, then hold Ctrl, tap V twice to browse its clips, and release Ctrl (it pastes).\
  **Expected:** Clipjump Rust records your copy once; Clipjump's own clipboard writes while browsing are not recorded (log: `IgnoredApp`).
- [ ] **11.** `data\clipjump-rs.log`\
  **Expected:** Lines like `capture seq 123: clip 4 text 24 B from notepad.exe`. Clip contents never appear in the log.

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

- [ ] **1.** In a second Notepad window, tap Ctrl+V.\
  **Expected:** `five` is pasted, as a normal paste. A dark preview flashes by the mouse.
- [ ] **2.** Hold Ctrl, V. Look at the preview, then release Ctrl.\
  **Expected:** The preview shows **{Default} Clip 1 of 5** in blue and the text `five` below it, without taking focus (the caret keeps blinking). On release, `five` is pasted.
- [ ] **3.** Hold Ctrl, V, V, V; release.\
  **Expected:** The preview steps through Clip 2 and Clip 3; `three` (the 3rd-newest) is pasted.
- [ ] **4.** Tap Ctrl+V.\
  **Expected:** `three` is pasted again: the next paste mode starts on the last pasted clip (PreserveClipPos).
- [ ] **5.** Hold Ctrl, V, then C three times; release.\
  **Expected:** C moves one newer each time and wraps from Clip 1 to Clip 5.
- [ ] **6.** Hold Ctrl, V, V, V, V, V, V; release.\
  **Expected:** After Clip 5 the preview wraps to Clip 1.
- [ ] **7.** Hold Ctrl, V, A; release.\
  **Expected:** A jumps to Clip 1; `five` is pasted.
- [ ] **8.** Hold Ctrl, V, 3; release. Then hold Ctrl, V, `-`, 1; release.\
  **Expected:** `3` jumps three clips older (Clip 4, `two`). `-` adds "Number keys jump to newer clips" to the preview, and `1` then moves one newer.
- [ ] **9.** Copy something new, then hold Ctrl, V, X.\
  **Expected:** The header turns amber: **Cancel · {Default} Clip 1 of 6**, with "Release Ctrl to close without pasting." V and C do nothing now.
- [ ] **10.** Release Ctrl.\
  **Expected:** Nothing is pasted; a short "Cancelled" note. Ctrl+V tapped afterwards pastes the newest clip, so the clipboard is unchanged.
- [ ] **11.** Hold Ctrl, V, V, X, X. Release.\
  **Expected:** After the second X the header turns red: **Delete · …**. On release a "Clip deleted" note; the tray tooltip count drops by 1 and `--list` no longer shows that clip.
- [ ] **12.** Hold Ctrl and Shift, V (Shift held from the start).\
  **Expected:** No paste mode: Ctrl+Shift+V goes to the app unchanged.
- [ ] **13.** Hold Ctrl, V, then also hold Shift; release Ctrl, then Shift.\
  **Expected:** The clip is pasted as plain Ctrl+V (not Ctrl+Shift+V) and then deleted (pop): the count drops by 1.
- [ ] **14.** Copy a password from KeePass (or KeePassXC), then tap Ctrl+V in a text field.\
  **Expected:** The password is pasted, not an older clip. Holding Ctrl, V shows **{Default} Clipboard** and "Text that Clipjump Rust didn't record." The password is never shown. V moves on to the recorded clips.
- [ ] **15.** In Paint, copy a selection; tap Ctrl+V back in Paint.\
  **Expected:** The image is pasted (images aren't recorded until M3; the preview says "An image that …"). From M3 on, the image is a clip and the preview shows it.
- [ ] **16.** Switch the keyboard layout to Polish (Programmer) or German. Type AltGr+Z (Polish: `ż`) or AltGr+Q (German: `@`), then AltGr+V.\
  **Expected:** The AltGr characters are typed as usual, and AltGr+V doesn't open paste mode. (AltGr is Ctrl+Right Alt to Windows.)
- [ ] **17.** Start Notepad as administrator; tap Ctrl+V in it.\
  **Expected:** A normal paste of whatever is on the clipboard; paste mode doesn't open there. Windows hides keys typed into an administrator window from programs that aren't, and blocks their simulated keys (UIPI). Run Clipjump Rust as administrator to use paste mode there. Log: `foreground window is elevated: Ctrl+V passes through`.
- [ ] **18.** Hold Ctrl, V, then (still holding Ctrl) press Alt+Del. On the Ctrl+Alt+Del screen let go of all keys and choose **Lock**, then sign in again. Repeat, choosing **Cancel** instead.\
  **Expected:** Both times paste mode is gone and nothing was pasted. The log says `paste mode: cancelled (session locked)` or `(Ctrl is up but its release was missed)`.
- [ ] **19.** Exit, and start again with a new data folder (`--data %TEMP%\cjrs-m2-empty`). Empty the clipboard in PowerShell with the command below this list. Hold Ctrl, V.\
  **Expected:** The preview says **{Default} Clip 0 of 0** and "No clips yet." Release: nothing happens.
- [ ] **20.** `data\clipjump-rs.log`\
  **Expected:** Lines like `keyboard hook installed`, `paste mode: open on Some(Clip(0)) of 5 clips`, `paste mode: Paste { index: 2, pop: false }`, `clip 4 deleted`. Clip text never appears.

Emptying the clipboard for step 19:

```powershell
Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Clipboard]::Clear()
```

## M3: images, files and rich text

Exit the original Clipjump first. Start from an empty data folder, and have Paint, Explorer, Word (or WordPad) and a browser at hand. If you have a second monitor with a different scale (for example 100 % and 150 %), keep it on for step 13.

```bat
:: cmd
clipjump-rs.exe --data %TEMP%\cjrs-m3 --debug
```

```powershell
# PowerShell
.\clipjump-rs.exe --data $env:TEMP\cjrs-m3 --debug
```

- [x] **1.** Snip a screenshot (Win+Shift+S, drag a rectangle).\
  **Expected:** The "Transferred to Clipjump Rust {Default}" note appears; the tray tooltip says 1 clip.
- [x] **2.** In Notepad, copy a line of text. Then, in Paint, hold Ctrl, V, V.\
  **Expected:** The preview steps from the text (Clip 1) to **Clip 2**: a picture of the screenshot, sharp, with "Image, W × H" under it in grey, the size in pixels of what you snipped.
- [x] **3.** Release Ctrl.\
  **Expected:** The screenshot is pasted into Paint.
- [x] **4.** Snip the same area again without changing anything on screen.\
  **Expected:** No note and no new clip: the same picture isn't recorded twice. (If something on screen changed, such as the clock, it is a new clip.)
- [x] **5.** In a browser, right-click an image with transparent parts (a logo on a website) > Copy image. Hold Ctrl, V.\
  **Expected:** A new image clip; transparent parts show the dark preview background, without black or white fringes. Paste it into Word or PowerPoint: the transparency is kept. Paste it into Paint: the picture is pasted (transparent parts may turn white).
- [x] **6.** In Explorer, select two files and press Ctrl+C. Hold Ctrl, V.\
  **Expected:** The preview reads "2 items in C:\…" with the two names below.
- [x] **7.** Copy some text (so the files are no longer the newest clip). Go to another folder in Explorer, hold Ctrl, V, V until the file clip shows, release.\
  **Expected:** Both files are copied into that folder.
- [x] **8.** Select a file in Explorer and press **Ctrl+X** (cut). Copy some text. Then in another folder, hold Ctrl, V, V to the file clip, release.\
  **Expected:** The file is **copied**, not moved: it is still in its first folder.
- [x] **9.** Cut a file (Ctrl+X) and tap Ctrl+V in another folder straight away.\
  **Expected:** The file is moved, as Explorer normally does: the clipboard still held Explorer's own cut, so it wasn't rewritten.
- [x] **10.** In Word (or WordPad), type a few words, make one **bold** and one red, copy them. Copy some plain text in Notepad. In Word, hold Ctrl, V, V to the Word clip, release.\
  **Expected:** The words are pasted with bold and color. In Notepad the same clip pastes as plain text. If the color is lost, click the Paste Options button that appears (or press Ctrl), and note whether "Keep Source Formatting" brings it back; also send the `clipboard seq …:` log line of the Word copy, which lists the formats Word offered.  <-
- [x] **11.** Copy the same Word words again, unchanged. Then make them italic and copy again. Copy plain text in Notepad, then hold Ctrl, V, V to the Word clip in Word, release.\
  **Expected:** Neither copy adds a clip (no note; the count stays the same). The log says `same text as clip …; its formatting was updated` for the italic copy. The paste is italic: the clip holds the formatting copied last (PLAN.md decision 14).
- [x] **12.** In Excel, select a few cells and copy them. Hold Ctrl, V.\
  **Expected:** A text clip with the cells' text (tabs between columns). Pasting it into Word gives a table; into Notepad, text. The log shows no delay; it says `clip … text`.
- [x] **13.** Move the mouse to the other monitor and hold Ctrl, V on the image clip; then do the same on the first monitor.\
  **Expected:** On each monitor the picture and the text are sharp, and the picture has the same size next to the text on both.
- [x] **14.** Hold Ctrl, V to the screenshot clip, X, X, release.\
  **Expected:** "Clip deleted"; the count drops by 1. Hold Ctrl, V again: no picture of the deleted clip shows anywhere.
- [x] **15.** List the clips with `--list` (as in M1).\
  **Expected:** Kinds `image`, `files` and `text`, with sizes. No contents.
- [x] **16.** `data\clipjump-rs.log`\
  **Expected:** Lines like `capture seq 812: clip 5 image 8294440 B from SnippingTool.exe` and `clip 6 files 132 B from explorer.exe`. No file names or text.

## M4: settings and tray

Since M8 the tray menu has no "Edit settings file" or "Reload settings" (every setting is in the Settings dialog). To rerun the steps that use them, open `clipjump-rs.toml` from Open data folder; saving it still reloads it.

Exit the original Clipjump first. Start from an empty data folder, with Notepad at hand:

```bat
:: cmd
clipjump-rs.exe --data %TEMP%\cjrs-m4 --debug
```

```powershell
# PowerShell
.\clipjump-rs.exe --data $env:TEMP\cjrs-m4 --debug
```

- [x] **1.** Right-click the tray icon.\
  **Expected:** Settings..., Edit settings file, Reload settings, Open data folder, then Run at startup and Disable (both unticked), then **About Clipjump Rust** (bold), then Exit.
- [x] **2.** Choose Edit settings file.\
  **Expected:** Notepad opens `%TEMP%\cjrs-m4\clipjump-rs.toml`, with a comment above every setting. Leave it open.
- [x] **3.** In Notepad, add a comment of your own at the end of the `max_clips` line (`max_clips = 0  # my note`) and save. Then open Settings... from the tray menu.\
  **Expected:** Within about 2 seconds of saving, a note "Settings reloaded" appears by the mouse. The dialog shows the defaults: keep 0 clips, the note and the original Clipjump's two exe names ticked or listed, Ctrl + V, preview by the mouse (X and Y greyed out), delay 0.
- [x] **4.** In the dialog, set "Open paste mode with" to Ctrl + **B** and press OK. In Notepad, reopen the file (File > Open, or close and Edit settings file again).\
  **Expected:** The file says `trigger = "Ctrl+B"`; your `# my note` and all other comments are still there, in the same places.
- [x] **5.** Copy two lines in Notepad. Hold Ctrl and tap **B**, then V… then release.\
  **Expected:** Ctrl+B opens paste mode at once (no restart) and pastes the clip shown. A Ctrl+V tap now pastes as usual, without paste mode.
- [x] **6.** In Notepad, change the trigger line to `trigger = "Ctrl+X"` and save.\
  **Expected:** A note: "Settings file, line 25: trigger can't be Ctrl+X: X is a paste-mode key. The previous settings stay in effect." Ctrl+B still opens paste mode.
- [x] **7.** Make it `trigger = "Ctrl+V` (missing closing quote) and save.\
  **Expected:** A note naming that line, "not valid TOML (…)". Ctrl+B still works. Fix it to `"Ctrl+V"` and save: "Settings reloaded", and Ctrl+V opens paste mode again.
- [x] **8.** Add a line `max_clip = 3` (misspelt) under `[capture]` and save.\
  **Expected:** "Settings reloaded" and a second line: `unknown setting "max_clip" in [capture] is ignored`. Remove the line again.
- [x] **9.** Copy 5 different lines. In Settings, set "Keep at most" to 3 and press OK.\
  **Expected:** A question: "There are 6 clips now. Keeping at most 3 deletes the 3 oldest clips." (the count depends on step 5). Yes: the tray tooltip drops to 3 clips. Copy one more line: still 3 clips, and paste mode shows the 3 newest. Set it back to 0.
- [x] **10.** Settings: untick "Show a note after each copy", tick "Play a sound after each copy", OK. Copy a new line.\
  **Expected:** No note; a short high tone plays, also with the Windows sound scheme set to "No Sounds". Undo both.
- [x] **11.** Settings: tick "Record a copy that is identical to the newest clip", OK. Copy the same line twice.\
  **Expected:** The count goes up by 2. Untick it again.
- [x] **12.** Settings: "Show the preview" = Below the text cursor, OK. In Notepad, put the text cursor in the middle of the window, move the mouse to a corner, hold Ctrl, V.\
  **Expected:** The preview appears just below the text cursor, not by the mouse. Try it in a browser's address bar or Word too; where the cursor can't be found, the preview goes by the mouse.
- [x] **13.** Settings: At a fixed position, X 100, Y 100, delay 400, OK. Hold Ctrl, V and keep holding.\
  **Expected:** The preview appears after a short pause, near the top-left of the main monitor, wherever the mouse is. A quick Ctrl+V tap pastes without showing it. Set it back to By the mouse and 0.
- [x] **14.** Tray menu > Disable.\
  **Expected:** The icon turns grey; the tooltip ends in "(disabled)"; a note says copies aren't recorded. Copy a line: no note, the count doesn't change. Ctrl+V pastes as usual, without paste mode. Restart Explorer: the icon comes back grey.
- [x] **15.** Tray menu: Disable is ticked; choose it again.\
  **Expected:** The icon is in color again. Hold Ctrl, V: paste mode starts on a "Clipboard" entry (the line copied while disabled), then the clips.
- [x] **16.** Tray menu > Open data folder.\
  **Expected:** Explorer opens `%TEMP%\cjrs-m4\data` with `clipjump-rs.db` and the log.
- [x] **17.** Tray menu > Run at startup. Then check Task Manager > Startup apps (or `reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v clipjump-rs`).\
  **Expected:** The item is ticked; the file says `run_at_login = true`; the Run value is `"…\clipjump-rs.exe" --data "…\cjrs-m4"`. Log off and on: Clipjump Rust is running, with the same clips.
- [x] **18.** Choose Run at startup again.\
  **Expected:** Unticked; the Run value is gone.
- [x] **19.** Settings: type `KeePass` (without `.exe`) in the programs list and press OK.\
  **Expected:** A message that the list must hold exe file names; the dialog stays open with the list selected. Cancel.
- [x] **20.** Exit. Start it again with the same `--data`.\
  **Expected:** The settings from the file are in effect (for example the trigger you left there). With `--debug`, the log has a `settings: trigger …` line at start and one after every change.

## M5: paste formats and the rest of paste mode

Exit the original Clipjump first. Start from an empty data folder, with Notepad at hand (Word too for step 8):

```bat
:: cmd
clipjump-rs.exe --data %TEMP%\cjrs-m5 --debug
```

```powershell
# PowerShell
.\clipjump-rs.exe --data $env:TEMP\cjrs-m5 --debug
```

In Notepad, type these three lines (the third has two spaces at each end), and leave empty lines below them for the pastes:

```text
first line. SECOND line
a-b
  padded text  
```

"Hold Ctrl, V, V" means: hold Ctrl down, tap V twice, keep holding Ctrl.

- [x] **1.** Copy line 1 without its line break, then line 2, then line 3 with its spaces.\
  **Expected:** Three notes; the tray tooltip says 3 clips.
- [x] **2.** Hold Ctrl, V, V, V (clip 3, `first line. SECOND line`). Tap Z three times, watching the preview. Release.\
  **Expected:** Under the header a dim line names the format: "Format: Common Formats" with the note "Release Ctrl to choose the format.", then "Format: Trim formatting" (the text doesn't change), then "Format: Sentence case" with the preview showing `First line. Second line`. Release pastes `First line. Second line`.
- [x] **3.** Hold Ctrl, V. Then Z. Release.\
  **Expected:** Paste mode starts on clip 3, still with "Format: Sentence case" (the format lasts across paste modes). Z removes the format line. Release pastes `first line. SECOND line` unchanged.
- [x] **4.** Hold Ctrl, V, A (`  padded text  `), Z, Z (Trim formatting). Release. Press End to see where the text ends.\
  **Expected:** `padded text` is pasted without the spaces. Then Hold Ctrl, V, Z, Z (back to no format line), X, release.
- [x] **5.** **Regex replace.** Hold Ctrl, V, then V or C until `a-b` is shown. Z (Common Formats). Release.\
  **Expected:** The "Common Formats - Clipjump Rust" window opens in front of Notepad. None is selected, the text box shows `a-b`, and Search for and Replace with are greyed out.
- [x] **6.** Choose Regex replace. Type `-` in Search for and `_` in Replace with. Press Paste.\
  **Expected:** The fields become available; the text box shows `a_b` as you type. Paste closes the window, Notepad is in front again and `a_b` is pasted.
- [x] **7.** Hold Ctrl, V (still `a-b`, format still Common Formats), release.\
  **Expected:** The window remembers Regex replace, `-` and `_`. Then:
  - Add `(` to Search for: the line under the list says "The search text is not a valid regular expression: …" and the text box shows `a-b`. Remove the `(`.
  - Press "Apply, then choose another": None is selected and the text box keeps `a_b`. Choose Numbered list: `1. a_b`. Paste: `1. a_b` and a line break are pasted.
  - Hold Ctrl, V, release again, then Cancel: nothing is pasted.
  - Hold Ctrl, V, Z, Z, Z (no format line), X, release.
- [x] **8.** In Word, type a word, make it bold and copy it. Hold Ctrl, V (the bold word), Z (Common Formats), release. Choose None and press Paste. Then do it again, choose UPPERCASE and Paste.\
  **Expected:** With None and the text unedited, the word is pasted bold. With UPPERCASE it is pasted in capitals, not bold (a formatted paste is plain text). Then Hold Ctrl, V, Z, Z, Z (no format line), X, release.
- [x] **9.** Snip a screenshot (Win+Shift+S). Hold Ctrl, V (the image), Z, Z. Release into Paint or Word.\
  **Expected:** The preview shows the picture, "Format: Trim formatting" and "Paste formats change text only: this clip is pasted as it is." The image is pasted. Then Hold Ctrl, V, Z, Z (no format line), X, release.
- [x] **10.** **Fix.** Hold Ctrl, V, then V until `first line. SECOND line` is shown; note its number k. Space. X, release. Copy a new line `fourth` in Notepad. Hold Ctrl, V, and V through the clips. X, release.\
  **Expected:** Space adds "Fixed" to the dim line. After copying `fourth`, the fixed clip is still clip k; the clips that were newer than it moved one place older around it. In a command prompt, `clipjump-rs.exe --data %TEMP%\cjrs-m5 --list` shows `[fixed]` on that row.
- [x] **11.** **Move to the top.** Hold Ctrl, V, then V until the oldest clip is shown. Q. Then V through the clips. X, release.\
  **Expected:** After Q the header says "Clip 1 of n" with the same clip. The fixed clip is still clip k.
- [x] **12.** Hold Ctrl, V, V until the fixed clip is shown. Space. X, release.\
  **Expected:** "Fixed" disappears from the dim line.
- [x] **13.** **To the clipboard.** Hold Ctrl, V, V (clip 2). S. Then tap Ctrl+V quickly.\
  **Expected:** Paste mode closes at S, with a note "{Default} Clip 2 is on the clipboard". The quick Ctrl+V pastes clip 2. The number of clips doesn't change.
- [x] **14.** **Multi-paste.** Hold Ctrl, V, A. Enter. V. Enter. Release.\
  **Expected:** The first Enter pastes clip 1 and paste mode stays open with "Pasted. Enter pastes again; releasing Ctrl closes paste mode." The second Enter pastes clip 2 straight after it. Release closes the preview without pasting again. Ctrl isn't stuck: typing a letter afterwards types the letter.
- [x] **15.** Hold Ctrl, V, A, Z (Common Formats). Enter. Z, Z, Z (no format line). X, release.\
  **Expected:** Before Enter, the preview says "Enter pastes it as it is; Common Formats opens only when you release Ctrl." Enter pastes clip 1 unchanged and no window opens.
- [x] **16.** **Tags.** Hold Ctrl, V, A. T.\
  **Expected:** Paste mode closes and the "Tags - Clipjump Rust" window opens in front, asking "{Default} Clip 1: tags, separated by spaces:".
- [x] **17.** Click into Notepad, leaving the Tags window open. Hold Ctrl, V, T.\
  **Expected:** A note "Close the open Clipjump Rust window first." Paste mode is closed.
- [x] **18.** In the Tags window, type `  work   notes ` and press OK. Hold Ctrl, V, A. X, release. Run `--list` as in step 10.\
  **Expected:** A note "Tags saved"; Notepad is in front again. The dim line says "Tags: work notes"; `--list` shows `tags: work notes`. T again, clear the field, OK: "Tags removed".
- [x] **19.** **Export.** Hold Ctrl, V, A. E. Then the same with the image from step 9.\
  **Expected:** A note "{Default} Clip 1 exported to" and the path `Documents\Clipjump Rust export 1.txt`, which holds the clip's text in UTF-8. The image gives `Clipjump Rust export 2.png`, which opens in Photos. An existing file is never overwritten.
- [x] **20.** **Help.** Hold Ctrl, V. F1. F1 again. X, release.\
  **Expected:** F1 shows "Paste mode keys, with Ctrl held" and the list of keys; F1 again shows the clip again.
- [x] **21.** **Default format.** Settings: Paste format = Sentence case, tick "Go back to this format after each paste", OK. Hold Ctrl, V, A. Release. Hold Ctrl, V, A, Z (no format line). Release. Hold Ctrl, V.\
  **Expected:** The file says `default_format = "sentence_case"` and `revert_format = true`. The first paste mode starts with "Format: Sentence case" and pastes in sentence case. The second pastes unchanged. The third starts on Sentence case again. Set Paste format back to None (as copied) and untick the box.
- [x] **22.** In the settings file (Edit settings file), set `cycle_formats = ["uppercase", "numbered_list"]` and `default_format = "lowercase"`, and save. Hold Ctrl, V, then tap Z four times. X, release.\
  **Expected:** "Settings reloaded". Paste mode starts on lowercase; Z goes to no format, UPPERCASE, Numbered list, then lowercase (a default that isn't in the list is added at the end of it).
- [x] **23.** Set `default_format = "regex_replace"` and save. Then `cycle_formats = ["none"]`. Then `trigger = "Ctrl+Z"`. Put back the defaults (`"none"`, `["common", "trim_formatting", "sentence_case"]`, `"Ctrl+V"`) at the end.\
  **Expected:** Each one gives a note naming its line, and the previous settings stay: `default_format can't be "regex_replace": it needs a search text, so it is only in Common Formats`, then `cycle_formats can't list "none": it is always first`, then `trigger can't be Ctrl+Z: Z is a paste-mode key`.
- [x] **24.** Exit.\
  **Expected:** The log has `settings:` lines with the format settings, and no clip text, tag text or search text.

## M6: channels and Action Mode

Exit the original Clipjump first: it has Ctrl+Shift+A too. Start from an empty data folder, with Notepad at hand:

```bat
:: cmd
clipjump-rs.exe --data %TEMP%\cjrs-m6 --debug
```

```powershell
# PowerShell
.\clipjump-rs.exe --data $env:TEMP\cjrs-m6 --debug
```

In Notepad, type the lines `one`, `two`, `three`, `four` and `five`, and leave empty lines below them for the pastes. "Action Mode" means: press Ctrl+Shift+A.

- [x] **1.** Copy `one`, `two` and `three`. Open Action Mode.\
  **Expected:** The popup "Action Mode" lists the keys (0–9, P, T, D, R, E, F2, Esc) and, dim, "Channels: [0 Default]". Typing in Notepad still works for keys that aren't in the list.
- [x] **2.** F2. F2 again. Esc.\
  **Expected:** F2 shows the paste-mode keys, with "Up / Down: next / previous channel" and "X: cancel, delete, move, copy, delete all", and "F2: back to Action Mode · Esc: close". F2 again shows the Action Mode keys. Esc closes it, and the Esc doesn't reach Notepad.
- [x] **3.** Action Mode, 5.\
  **Expected:** A note "There is no channel 5. 1 makes a new one."
- [x] **4.** Action Mode, 1.\
  **Expected:** A note "Channel 1 {1} is active"; the tray tooltip says "{1} — 0 clips".
- [x] fourfourfourthrethrefourthre**5.** Copy `four`. Hold Ctrl, V. Release.\
  **Expected:** The note after the copy says {1}. Paste mode shows "{1} Clip 1 of 1" and pastes `four`.
- [x] thre**6.** **Up and Down.** Hold Ctrl, V. Up. Up. Down. X (Cancel), release.\
  **Expected:** Up shows {Default} with its 3 clips, the second Up {1} again (it wraps), Down {Default}. Release pastes nothing. The tooltip now says {Default}: paste mode changed the active channel.
- [x] **7.** **Each channel remembers its place.** Hold Ctrl, V, V (clip 2, `two`). Release. Hold Ctrl, V, Up (to {1}), Up (back to {Default}).\
  **Expected:** After the paste of `two`, the next paste mode starts on `two` again; after Up, Up it is still on `two`. X, release.
- [x] **8.** **Move.** Hold Ctrl, V, then V until `one` is shown. X three times, watching the preview. Release.\
  **Expected:** X shows Cancel, then Delete, then "Move" with "Release Ctrl to choose the channel to move this clip to." The window "Move to a channel - Clipjump Rust" opens in front with "{Default} Clip 3 of 3: move it to", the list "0 - Default", "1 - 1", "2 - (a new channel)", and "1 - 1" selected. Double-click "1 - 1".
- [x] **9.** Look at the note and the clips.\
  **Expected:** A note "Clip moved to {1}". {Default} has 2 clips. Action Mode 1, then Hold Ctrl, V, and V or C through the clips: {1} has 2 clips, `one` as clip 1 and `four` as clip 2. X, release.
- [x] **10.** **Copy to a new channel.** In {1}, Hold Ctrl, V. X four times (Copy). Release. Choose "2 - (a new channel)" and OK.\
  **Expected:** A note "Clip copied to {2}". {1} still has 2 clips. Action Mode lists "0 Default · [1 1] · 2 2".
- [x] **11.** Move a clip and Cancel the window.\
  **Expected:** A note "Cancelled"; nothing moved.
- [x] **12.** **Move to its own channel.** In {1}, Hold Ctrl, V, then V or C until `four` (clip 2) is shown. X three times (Move). Release. Choose "1 - 1".\
  **Expected:** "Clip moved to {1}"; `four` is now clip 1 of {1}.
- [x] **13.** **Rename.** Action Mode, R.\
  **Expected:** The window "Rename channel - Clipjump Rust" asks "Channel 1 {1}: new name (start it with _ to protect it):" with `1` filled in. Type `pit` and OK: a note "Channel 1 is now {pit}"; the tooltip says {pit}.
- [x] **14.** **PitSwap.** Action Mode, 0. Action Mode, P. Then Action Mode, P again.\
  **Expected:** "PitSwap: now in {pit}", then "PitSwap off: back in {Default}". The tooltip follows.
- [x] **15.** **Protected channel.** Action Mode, 2. Action Mode, R, name it `_secret`. Copy `five`.\
  **Expected:** A high beep and the question "{_secret} is a protected channel / Record this copy in it? / Y: yes · N or Esc: no · Insert: record it in {Default} instead". The Y, N and Insert keys don't reach Notepad while it is open.
- [x] **16.** Press N. Copy `five` again and press Y. Copy `one` and press Insert.\
  **Expected:** N: "Not recorded". Y: `five` is recorded in {_secret} (the copy note says {_secret}). Insert: `one` is recorded in {Default}. Check with paste mode and Up/Down.
- [x] **17.** Copy `two` and, while the question is open, Hold Ctrl, V.\
  **Expected:** The question closes as with Esc (the copy isn't recorded), and paste mode opens. X, release.
- [x] **18.** **Delete all.** In {_secret}, Hold Ctrl, V. X five times, watching the preview. Release.\
  **Expected:** The fifth X shows "Delete all" with "Release Ctrl to delete all 1 clip in {_secret}. You are asked first." Release asks "Delete all 1 clip in {_secret}?" with "Fixed clips are deleted too. This can't be undone." and "Y: delete them · N or Esc: keep them". Press N: "Cancelled", the clip is still there.
- [x] **19.** Repeat step 18 and press Y.\
  **Expected:** "All 1 clip in {_secret} deleted"; paste mode in {_secret} says it has no clips, with "Up and Down switch to other channels."
- [x] **20.** **One-time stop.** Action Mode, 0. Action Mode, T. Look at the tray icon. Copy `three`. Copy `four`.\
  **Expected:** "One-time stop: the next copy isn't recorded."; the icon turns grey and the tooltip ends in "(one-time stop)". Copying `three` gives "One-time stop: that copy wasn't recorded." and the icon is normal again. `four` is recorded.
- [x] **21.** Action Mode, T. Action Mode, T. Copy `five`.\
  **Expected:** "One-time stop cancelled."; `five` is recorded.
- [x] **22.** **Disabled.** Tray menu > Disable. Action Mode, then D.\
  **Expected:** Action Mode opens while disabled and its D line says "Enable Clipjump Rust". D enables again.
- [x] **23.** **Tray.** Tray menu > Action Mode.\
  **Expected:** Action Mode opens. Esc.
- [x] **24.** **Hotkeys.** Settings: the group "Keys that work in any program" shows Ctrl+Shift+A, and two empty fields. Set PitSwap to `Ctrl+Alt+P` and One-time stop to `Ctrl+C`; OK.\
  **Expected:** A message names the one-time stop key: it can't be Ctrl+C. Set it to `Ctrl+V`: it can't be the trigger. Set it to `Ctrl+Alt+P`: it clashes with PitSwap. Clear it and OK. Ctrl+Alt+P now does PitSwap ({pit} and back). The file has `pitswap = "Ctrl+Alt+P"` under `[hotkeys]`.
- [x] **25.** In the settings file, set `action_mode = "Ctrl+Shift+Q"` and save. Start the original Clipjump (it has Ctrl+Shift+A; don't copy or paste while both run). Set `action_mode = "Ctrl+Shift+A"` again and save. Exit the original Clipjump.\
  **Expected:** Ctrl+Shift+Q opens Action Mode after the first save. The second save gives a note "Ctrl+Shift+A (Action Mode) is in use by another program." If no note appears, the original catches the key with its keyboard hook instead of registering it: write that down. Save the file once more after exiting the original, and Ctrl+Shift+A works again.
- [x] **26.** Exit and start Clipjump Rust again with the same command. Run `clipjump-rs.exe --data %TEMP%\cjrs-m6 --list`.\
  **Expected:** It starts in {Default}, and the channels and their clips are kept. `--list` prints one section per channel: "0 {Default}: … clips", "1 {pit}: …", "2 {_secret}: 0 clips".
- [x] **27.** Exit.\
  **Expected:** The log has channel numbers, `action mode` and `pitswap` lines, and no clip text or channel names.

## M7: history and search-paste mode

Start from an empty data folder, with Notepad at hand:

```bat
:: cmd
clipjump-rs.exe --data %TEMP%\cjrs-m7 --debug
```

```powershell
# PowerShell
.\clipjump-rs.exe --data $env:TEMP\cjrs-m7 --debug
```

In Notepad, type the lines `apple pie`, `banana split`, `cherry tart`, `apple crumble` and `date loaf`, and leave empty lines below them for the pastes.

- [x] **1.** Copy the five lines, one at a time. Tray menu > History.\
  **Expected:** The window "History - Clipjump Rust" lists 5 entries, newest (`date loaf`) first, with Copied, Size and From (Notepad's exe name). The status line says "5 entries, …" and the search box has the focus.
- [x] **2.** Type `apple`. Then `APPLE CRUM`.\
  **Expected:** `apple` leaves 2 entries ("2 of 5 entries"); `APPLE CRUM` leaves only `apple crumble`.
- [x] **3.** **Insta-paste.** Press Down (to the list), then Space.\
  **Expected:** The window closes and `apple crumble` is pasted into Notepad. The tray tooltip still says 5 clips (the paste isn't recorded). Hold Ctrl, V: paste mode starts on "{Default} Clipboard". X, release.
- [x] **4.** Open History again. Click the Size header, then Copied twice. Double-click `banana split`.\
  **Expected:** The list sorts by size with an arrow in the header; Copied sorts oldest first, then newest first again. The preview window "Text, 1 line - Clipjump Rust" shows `banana split`. Type `split` in Find and press Enter: it is selected. Esc closes the preview.
- [x] **5.** Select `cherry tart` and press Ctrl+C. Close the window.\
  **Expected:** "Transferred to Clipjump Rust {Default}" appears: the copy is recorded (6 clips). History now has 6 entries.
- [x] **6.** Open History; select `date loaf`, Del. Right-click an entry.\
  **Expected:** `date loaf` is gone and the next entry is selected. The menu has Preview, Paste, Copy, Export to a file and Delete.
- [x] **7.** **Search-paste mode.** Close History. In Notepad, Hold Ctrl, V, F. Release Ctrl. Type `tart`.\
  **Expected:** A search box opens where the preview was, with "Search all channels" in grey, and the preview moves below it showing paste mode's clip and the keys. Releasing Ctrl doesn't paste. After `tart`: "{Default} Clip 1 of 6" (`cherry tart`, copied again in step 5) with "Match 1 of 2"; Up shows the older `cherry tart`, "Clip 4 of 6".
- [x] **8.** Type a space and `zzz`. Press Enter. Delete `zzz` again.\
  **Expected:** "No match"; Enter does nothing. Without `zzz` the match is back.
- [x] **9.** Clear the box and type `apple`. Press Up, Up, Down. Press Enter.\
  **Expected:** "Match 1 of 2", Up "Match 2 of 2" (older), Up wraps to 1, Down to 2. Enter pastes the match shown into Notepad and closes the box.
- [x] **10.** **Other channels.** Action Mode, 1 (a new channel). Copy `banana split` again. Action Mode, 0. Hold Ctrl, V, F, type `banana`.\
  **Expected:** The first match is in {Default} (the active channel first), Up shows the one in {1}. Esc: "Cancelled", nothing pasted, Notepad has the focus.
- [x] **11.** Hold Ctrl, V, F, type `banana`, Up (to {1}), then hold Ctrl and press F.\
  **Expected:** The box closes and paste mode shows "{1} Clip 1 of 1". Release Ctrl: it pastes `banana split`, and the active channel is {1} (tooltip).
- [x] **12.** **Multi-paste.** Hold Ctrl, V, F, type `apple`, then hold Ctrl and press Enter twice; Esc.\
  **Expected:** Each Ctrl+Enter pastes the match into Notepad and the box comes back. Esc ends it.
- [x] **13.** Hold Ctrl, V, F; click on the Notepad window.\
  **Expected:** The box closes ("Cancelled").
- [x] **14.** **The pit and incognito.** Action Mode, R, name channel 1 `pit`. Copy `pit only` (it goes to {pit}, the active channel). Action Mode, 0. Tray menu > Incognito; copy `secret`. Open History.\
  **Expected:** Neither `pit only` nor `secret` is in the history (both are clips). With Incognito on, the menu item is checked and the tooltip ends in "(incognito)". Turn it off again.
- [x] **15.** **Keys.** Settings: the dialog has two columns, with History (Remember copies for 30 days, two checkboxes) and four keys. Set History to `Ctrl+Alt+H` and OK. Press Ctrl+Alt+H; press it again with the window open. Close it. Action Mode, H.\
  **Expected:** Ctrl+Alt+H opens the History window, and again brings it to the front. Action Mode H opens it too.
- [x] **16.** Settings: uncheck "Close the History window after pasting"; OK. In History, Space on an entry.\
  **Expected:** It is pasted into Notepad and the History window comes back to the front.
- [x] **17.** Settings: check "Also keep copied images"; OK. Snip a screenshot (Win+Shift+S). In History, double-click it.\
  **Expected:** An "Image" entry; the preview shows the picture fitted to the window, titled "Image, w × h - Clipjump Rust". Resize the window: the picture follows. Copy pastes into Paint.
- [x] **18.** In History, "Clear all..."; answer No, then do it again and answer Yes.\
  **Expected:** No keeps everything; Yes asks "Delete all N entries in the history? This can't be undone." first, then the list is empty.
- [x] **19.** **Retention.** Copy two lines. Settings: Remember copies for `0` days; OK.\
  **Expected:** It asks "Turning the history off deletes 2 entries from the history." Yes. Tray menu > History says the history is off.
- [x] **20.** Exit and start Clipjump Rust again with the same command. Run `clipjump-rs.exe --data %TEMP%\cjrs-m7 --list`.\
  **Expected:** The clips are kept; `--list` ends with "History: 0 entries, 0 B".
- [x] **21.** Set `keep_days = 30` in the file, save, copy a line, exit and start again.\
  **Expected:** History has that one entry after the restart.
- [x] **22.** Exit.\
  **Expected:** The log has `history entry`, `search-paste mode` and `history window` lines, and no clip text, search text or tags.

## M8: tools and polish

Start from an empty data folder, with Notepad and File Explorer at hand:

```bat
:: cmd
clipjump-rs.exe --data %TEMP%\cjrs-m8 --debug
```

```powershell
# PowerShell
.\clipjump-rs.exe --data $env:TEMP\cjrs-m8 --debug
```

In Notepad, type the lines `hello world`, `held text` and `win copy`, and leave empty lines below them for the pastes. In File Explorer, make a test folder with a short `.txt` file and a `.png` file in it.

- [x] **1.** Tray menu > Settings.\
  **Expected:** The Copying group has a "Record only copies made with Win+C and Win+X…" checkbox (off) and "Copies aren't recorded in 2 programs." with a "Programs to ignore..." button. "Keys that work in any program" lists nine keys, all empty but Action Mode. "Editing clips" shows `notepad.exe` and `mspaint.exe`. Cancel.
- [x] **2.** **Edit a clip.** Copy `hello world`. Hold Ctrl, V, T, tag it `keep`. Hold Ctrl, V, H.\
  **Expected:** Paste mode closes and Notepad opens "Clipjump Rust clip 1.txt" (on Windows 11, as a new tab) holding `hello world`. A note says "{Default} Clip 1 is open in notepad.exe. Each time you save the file, the clip changes."
- [x] **3.** In that file, change the text to `hello edited` and press Ctrl+S. Go back to your document. Hold Ctrl, V.\
  **Expected:** Within about a second of the save, "Clip changed" appears. Paste mode shows `hello edited` as Clip 1 with "Tags: keep"; releasing Ctrl pastes `hello edited`. The tray tooltip still says 1 clip. (This is the M8 check "Edit a clip with H and paste the edited text".)
- [x] **4.** Change the text again to `hello twice` and save. Hold Ctrl, V; release.\
  **Expected:** "Clip changed" again, and `hello twice` is pasted. Close the editor's tab without saving anything else.
- [x] **5.** **Images.** Snip a screenshot (Win+Shift+S). Hold Ctrl, V, H.\
  **Expected:** Paint opens "Clipjump Rust clip 2.png". Draw a line, Ctrl+S: "Clip changed", and Hold Ctrl, V shows the picture with the line. X, release. Close Paint.
- [x] **6.** In File Explorer, select the `.txt` file and press Ctrl+C. Hold Ctrl, V, H.\
  **Expected:** A note: "Clipjump Rust could not edit the clip: Clips of copied files can't be edited."
- [x] **7.** **Hold clip.** In Notepad, select `held text`. Action Mode, B.\
  **Expected:** The popup "Held, not recorded" shows `held text` and "Ctrl+V: paste it · Insert: record it in {Default} · F2: Common Formats · Esc: close". The tray tooltip's count doesn't change.
- [x] **8.** Click an empty line in Notepad and tap Ctrl+V.\
  **Expected:** The popup closes and `held text` is pasted (paste mode opens on its "Clipboard" entry for that moment). The count still hasn't changed.
- [x] **9.** Select `held text` again; Action Mode, B; press Insert.\
  **Expected:** "Transferred to Clipjump Rust {Default}": now it is a clip (one more in the tooltip).
- [x] **10.** Select `held text`; Action Mode, B; press F2. Choose UPPERCASE and Paste.\
  **Expected:** The Common Formats window opens on `held text`; `HELD TEXT` is pasted into Notepad.
- [x] **11.** Click in Notepad without selecting anything; Action Mode, B.\
  **Expected:** After about a second and a half: "Nothing was copied, so there is nothing to hold."
- [x] **12.** **Copy from File Explorer.** In the test folder, select the `.txt` and the `.png` file. Action Mode, C. Paste into Notepad with a quick Ctrl+V.\
  **Expected:** "Transferred…" and the two full paths are pasted, one per line.
- [x] **13.** Action Mode, X; paste. Then select only the `.txt` file, Action Mode, F; paste.\
  **Expected:** X pastes the folder's path; F pastes the file's text.
- [x] **14.** Select only the `.png` file; Action Mode, F. Hold Ctrl, V.\
  **Expected:** The clip is the picture (paste mode shows it). X, release.
- [x] **15.** Select both files; Action Mode, F. Then in Notepad, Action Mode, C.\
  **Expected:** "…could not copy the file's contents: Select one file to copy its contents." In Notepad: "…could not copy the path: This works in File Explorer and on the desktop."
- [x] **16.** On the desktop, select a file or shortcut; Action Mode, C. If File Explorer has two tabs, select a file in the second tab and try C there.\
  **Expected:** The desktop item's path is copied; in the tab, the path of the file in the tab you see.
- [x] **17.** **Ignore list.** Action Mode, L.\
  **Expected:** "Ignore list - Clipjump Rust" lists `Clipjump.exe` and `Clipjump_x64.exe` as Program.
- [x] **18.** Click "Pick a window", then click in the Notepad window.\
  **Expected:** The status line says "Click the window to ignore. Esc cancels." After the click, a menu offers "Ignore the program Notepad.exe" and "Ignore windows of the class Notepad". Choose the class: the list gets "Notepad", Window class. OK: "Ignore list saved".
- [x] **19.** In Notepad, copy `win copy`. Then tap Ctrl+V in Notepad, and Hold Ctrl, V in another program (such as the browser's address bar); X, release.\
  **Expected:** The copy isn't recorded (no note, same count). In Notepad Ctrl+V is a normal paste (no paste mode). Elsewhere, paste mode shows the copy as its "Clipboard" entry. (This is the M8 check "copies there aren't recorded".)
- [x] **20.** Settings: the line says "Copies aren't recorded in 2 programs and 1 kind of window." Click "Programs to ignore...", remove Notepad, OK, OK. Copy `win copy` in Notepad.\
  **Expected:** It is recorded again ("Transferred…").
- [x] **21.** **Channel Organizer.** Action Mode, O.\
  **Expected:** "Channel Organizer - Clipjump Rust": on the left "0 - Default (N clips), active", on the right that channel's clips newest first, numbered as in paste mode, with Size, Copied, From and Tags (`keep` on the edited clip). The status line lists the keys.
- [x] **22.** Select clip 1 and press Alt+Down twice (or "Move down"). Close the window. Hold Ctrl, V, A, V, V.\
  **Expected:** In the Organizer the clip moves down and stays selected. Paste mode shows the new order: A shows the clip that was 2, and the moved clip is now Clip 3. X, release. (This is the M8 check "Reorder clips in the Organizer and see the new order in PM".)
- [x] **23.** In the Organizer: "New..." channel `work`; select Default, select a clip, "Move to..." `work`; another clip "Copy to..." `work`. Select `work` and press Enter.\
  **Expected:** `work` is channel 1 with 2 clips; Default has one clip less. Enter makes `work` active ("active" moves; the tray tooltip says {work}).
- [x] **24.** Select `work`, F2, rename it `_work`. Make a channel 2 with "New...", then select `_work` and press Alt+Down.\
  **Expected:** `_work` and channel 2 swap numbers; the clips go with them. Alt+Up on channel 1 doesn't move above Default.
- [x] **25.** Select `_work` and press Del.\
  **Expected:** It asks "Delete channel N {_work} and its 2 clips? …". Yes: it is gone, the channels after it move down a number, and Default is active.
- [x] **26.** In Default, select a clip and press Space; then Ctrl+H on a text clip; then Enter.\
  **Expected:** Space pastes it into Notepad (Notepad stays in front). Ctrl+H opens it in Notepad. Enter opens the preview; its Copy puts it on the clipboard.
- [x] **27.** **Win shortcuts.** Settings: check "Record only copies made with Win+C and Win+X…"; OK. In Notepad, select `win copy` and press Ctrl+C. Hold Ctrl, V.\
  **Expected:** No note, nothing recorded; paste mode opens on "{Default} Clipboard". X, release.
- [x] **28.** Select `win copy` and press Win+C; then select it and press Win+X.\
  **Expected:** Win+C copies and records it ("Transferred…"); Win+X cuts it from Notepad and records it. Neither opens anything of Windows' own.
- [x] **29.** Settings: set Hold to `Win+C`; OK.\
  **Expected:** "The Hold key can't be Win+C: with win_shortcuts it copies or cuts." Clear it, uncheck the Win shortcuts box, OK. Ctrl+C records again.
- [x] **30.** **Keys.** Settings: Channel Organizer `Ctrl+Alt+O`, Hold `Ctrl+Alt+B`, Copy file paths `Ctrl+Alt+1`; OK. Try each one (Hold in Notepad with text selected, Copy file paths in File Explorer).\
  **Expected:** Each does what its Action Mode key does.
- [x] **31.** **History.** Tray menu > History. Select a text entry, press Alt+C; then Ctrl+H.\
  **Expected:** Alt+C shows "Held, not recorded" with the entry (Esc closes it). Ctrl+H opens it in Notepad as "Clipjump Rust history N.txt"; change and save it: the History window shows the new text. The right-click menu has Hold and Edit too.
- [x] **32.** **The trigger.** In `clipjump-rs.toml`, set `trigger = "Ctrl+H"` and save.\
  **Expected:** A note names the line: "can't be Ctrl+H: H is a paste-mode key"; Ctrl+V keeps working. Set it back.
- [x] **33.** **Settings only in the dialog.** Right-click the tray icon; then choose Settings.\
  **Expected:** The menu has Settings... and Open data folder, but no "Edit settings file" or "Reload settings". The Settings dialog has no "Edit settings file" button; under "Go back to this format after each paste" it says "Z in paste mode steps through: Common Formats, Trim formatting and Sentence case." with a "Formats for Z..." button.
- [x] **34.** Press "Formats for Z...". Untick Trim formatting, tick UPPERCASE, and with UPPERCASE selected press Move up until it is first. OK, then OK in Settings. In Notepad, copy `zz test`, hold Ctrl, press V, tap Z four times, then X and release.\
  **Expected:** The window lists the formats with check boxes, the ticked ones first, and the line under the list describes the selected one; Space ticks too. After OK the Settings line reads "… UPPERCASE, Common Formats and Sentence case." Z goes UPPERCASE, Common Formats, Sentence case, then back to none. `clipjump-rs.toml` has `cycle_formats = ["uppercase", "common", "sentence_case"]`. Put back the original three (Common Formats, Trim formatting, Sentence case) the same way; Cancel in the window changes nothing.
- [x] **35.** Exit.\
  **Expected:** `%TEMP%\clipjump-rs-edit` is gone. The log has `editing`, `hold`, `organizer` and `ignore list` lines, and no clip text.

## M9: administrator windows

This needs an administrator: the account Windows asks for when you choose "Run as administrator". Exit every copy of Clipjump Rust first. In a normal Notepad window, type the lines `one`, `two` and `three`. In step 1 you start a second Notepad as administrator; type the line `admin copy` in it.

**Part 1: the portable exe** (as before). Start it with an empty data folder:

```bat
:: cmd
target\release\clipjump-rs.exe --data %TEMP%\cjrs-m9 --debug
```

```powershell
# PowerShell
.\target\release\clipjump-rs.exe --data $env:TEMP\cjrs-m9 --debug
```

- [ ] **1.** Start Notepad with "Run as administrator" (Start menu: right-click Notepad). Copy `one`, `two` and `three` from the normal Notepad, one at a time. Click in the administrator Notepad, hold Ctrl, V, V, release.\
  **Expected:** No paste mode: `three` is pasted once, as a normal Ctrl+V. The log says "foreground window is elevated: Ctrl+V passes through". (This is the M9 check "The portable exe still passes Ctrl+V through there".)
- [ ] **2.** About > "Show details".\
  **Expected:** "Programs running as administrator: Ctrl+V pastes as usual there. Paste mode works there in the installed copy (see the README)." The log has "running as administrator: false; UI access: false". Exit.

**Parts 2 and 3 are superseded by M10:** the `tools\uiaccess` scripts they use are gone, and the setup installs the copy for all users instead. Checks 6–14 are run in M10 (part 2) on the copy the setup installs. Part 1 still applies.

**Part 2: build and install.**

- [ ] **3.** As yourself, in this folder: `powershell -ExecutionPolicy Bypass -File tools\uiaccess\build.ps1`.\
  **Expected:** It ends with "Done:" and the paths of `target\uiaccess\clipjump-rs.exe` and `clipjump-rs-signing.cer`, and the command for the next step. The first run also says "Made <thumbprint>, valid until …".
- [ ] **4.** Start PowerShell with "Run as administrator", go to this folder and run `powershell -ExecutionPolicy Bypass -File tools\uiaccess\install.ps1`.\
  **Expected:** "Trusting the certificate on this computer: <thumbprint>" (or "already trusted"), "Installed: C:\Program Files\Clipjump Rust\clipjump-rs.exe", the Start menu path and the next steps. No warning about the signature. Then `Get-AuthenticodeSignature "C:\Program Files\Clipjump Rust\clipjump-rs.exe"` says `Valid`.
- [ ] **5.** As yourself, try to start the built exe outside Program Files: `.\target\uiaccess\clipjump-rs.exe`.\
  **Expected:** Windows refuses: PowerShell says the requested operation requires elevation (Explorer or cmd show an error instead). Only the installed copy runs.

**Part 3: the installed copy.** Start it with an empty data folder. Start it with `start` or `Start-Process`: PowerShell can't start it with `&`, because Windows has to check it first.

```bat
:: cmd
start "" "C:\Program Files\Clipjump Rust\clipjump-rs.exe" --data %TEMP%\cjrs-m9i --debug
```

```powershell
# PowerShell
Start-Process "C:\Program Files\Clipjump Rust\clipjump-rs.exe" -ArgumentList '--data', "$env:TEMP\cjrs-m9i", '--debug'
```

- [ ] **6.** About > "Show details".\
  **Expected:** "Mode: set by --data" and "Programs running as administrator: paste mode works there (installed copy, UI access)." The log has "running as administrator: false; UI access: true".
- [ ] **7.** Copy `one`, `two` and `three` from the normal Notepad. Click in the administrator Notepad, hold Ctrl, V, V, release.\
  **Expected:** Paste mode opens over the administrator Notepad, and `two` (the 2nd-newest clip) is pasted. (This is the M9 check.) The log doesn't say Ctrl+V passes through.
- [ ] **8.** In the administrator Notepad, tap Ctrl+V; then hold Ctrl, V, X, release.\
  **Expected:** The tap pastes `three`. X, release closes paste mode without pasting.
- [ ] **9.** In the administrator Notepad, select `admin copy` and press Ctrl+C. Hold Ctrl, V.\
  **Expected:** "Transferred to Clipjump Rust {Default}", and paste mode shows `admin copy` as the newest clip. X, release.
- [ ] **10.** In the administrator Notepad, select some text; Ctrl+Shift+A, then B.\
  **Expected:** Action Mode opens over it; B shows "Held, not recorded" with the selected text (the copy reached the administrator Notepad). Esc.
- [ ] **11.** In the administrator Notepad, hold Ctrl, V, H.\
  **Expected:** The clip opens in your own Notepad (a new window or a tab of the normal one), not in the administrator one; the log has "starting a program through File Explorer". Change it and save: the clip changes. Close it.
- [ ] **12.** Tray menu > Open data folder; About > a Clipjump link.\
  **Expected:** File Explorer opens `%TEMP%\cjrs-m9i\data`; the browser opens the link.
- [ ] **13.** Exit. Start Clipjump Rust from the Start menu, then About > "Show details".\
  **Expected:** "Mode: per-user (%APPDATA%)", with the settings in `%APPDATA%\clipjump-rs`.
- [ ] **14.** Tray menu > Run at startup. Log off and on.\
  **Expected:** `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value `clipjump-rs` is `"C:\Program Files\Clipjump Rust\clipjump-rs.exe"`. After logging on, the installed copy runs (About says UI access) without any prompt.
- [ ] **15.** (Only to remove it.) Turn off Run at startup, exit, and as administrator run `powershell -ExecutionPolicy Bypass -File tools\uiaccess\uninstall.ps1`.\
  **Expected:** It removes the Start menu entry and `C:\Program Files\Clipjump Rust`, and says "No longer trusted: <thumbprint>". The portable exe still starts and works as in part 1.

## M10: installer

This needs the administrator account Windows asks for. Exit every copy of Clipjump Rust first. Have a normal Notepad with the lines `one`, `two` and `three`, and a Notepad started with "Run as administrator" with the line `admin copy`, as in M9.

**Before:** build the setup, and run its silent checks in Windows Sandbox (one sandbox at a time; it closes itself).

```powershell
# PowerShell, in this folder
powershell -ExecutionPolicy Bypass -File tools\installer\build.ps1
powershell -ExecutionPolicy Bypass -File tools\sandbox\test-installer.ps1 -Prepare C:\Temp\cjrs-sbx
Start-Process C:\Temp\cjrs-sbx\installer.wsb
# a few minutes later
Get-Content C:\Temp\cjrs-sbx\out\results.txt
```

- [x] **1.** The build.\
  **Expected:** It ends with "Done:" and `target\installer\clipjump-rs-setup-<version>.exe`, under 1 MB. `results.txt` ends with "0 failed": just for me (install, start, update while running, `--exit`, uninstall with `/DeleteData`, Run entry removed) and for all users (refusals, install over a planted M9 certificate, signature Valid, no key in `LocalMachine\My`, exactly one trusted root, update while running with a new root, uninstall).

**Part 1: just for me.**

- [x] **2.** Double-click the setup (if SmartScreen stops it: More info, Run anyway).\
  **Expected:** No UAC prompt. The first page offers "Just for me" (selected) and "For all users (needs an administrator)", each with its explanation; the Install button gets the UAC shield only while "For all users" is selected. Install: the finish page says it is installed just for you and that Ctrl+V pastes as usual in programs running as administrator. Leave "Start Clipjump Rust" ticked and Finish: the tray icon appears.
- [x] **3.** About > "Show details".\
  **Expected:** "Installed for you", "Mode: per-user (%APPDATA%)", settings in `%APPDATA%\clipjump-rs`. `%LOCALAPPDATA%\Programs\Clipjump Rust` holds `clipjump-rs.exe`, `clipjump-rs.installed`, `LICENSE.txt`, `NOTICE.txt` and `uninstall.exe`. The Start menu has Clipjump Rust; Settings > Apps lists Clipjump Rust with its version.
- [x] **4.** Copy `one`, `two` and `three`. In the administrator Notepad, hold Ctrl, V, V, release.\
  **Expected:** No paste mode: `three` is pasted once.
- [x] **5.** With Clipjump Rust running, double-click the setup again.\
  **Expected:** The first page is "Update Clipjump Rust", installed just for you, with no choice. Install: the running copy exits by itself (no message), and Finish starts it again. Its clips are still there.
- [x] **6.** Tray menu > Run at startup (on). Then uninstall from Settings > Apps.\
  **Expected:** The running copy exits. The uninstaller asks "Also delete your clips and settings?" with No as the default; answer No. The folder, the Start menu entry and the Settings > Apps entry are gone; `%APPDATA%\clipjump-rs` is still there; `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` has no `clipjump-rs` value.

**Part 2: for all users.**

- [x] **7.** Double-click the setup, choose "For all users", Install.\
  **Expected:** Exactly one UAC prompt, asking for the administrator account. The finish page says paste mode also works in programs running as administrator; Finish with "Start Clipjump Rust" ticked starts it as you (Task Manager > Details: the user name is yours, not the administrator's).
- [x] **8.** About > "Show details".\
  **Expected:** "Installed for all users" and "Programs running as administrator: paste mode works there (installed for all users, UI access)."
- [x] **9.** In PowerShell (as yourself): `Get-AuthenticodeSignature "C:\Program Files\Clipjump Rust\clipjump-rs.exe" | Format-List Status, SignerCertificate`, then `Get-ChildItem Cert:\LocalMachine\My, Cert:\LocalMachine\Root | Where-Object Subject -like '*Clipjump*' | Format-List PSParentPath, Subject, Thumbprint, HasPrivateKey, NotAfter`.\
  **Expected:** Status Valid, signer `CN=Clipjump Rust (this computer)`. One certificate, in `Root`, with HasPrivateKey False, valid for 50 years; nothing in `My`. If you had installed with M9's scripts, `CN=Clipjump Rust local code signing` is no longer in `Root`.
- [x] **10.** Run M9's checks 7–14 on this copy (paste mode, Ctrl+V tap, a copy and hold clip in the administrator Notepad, H opening your own Notepad, Open data folder and links, the Start menu, Run at startup), starting it from the Start menu, not with `--data`.\
  **Expected:** As in M9. (This is the M9 check: in Notepad started as administrator, hold Ctrl, V, V, release pastes the 2nd-newest clip.)
- [x] **11.** With it running, double-click the setup again.\
  **Expected:** The first page is "Update Clipjump Rust", installed for all users. One UAC prompt; the running copy exits by itself. Afterwards step 9 shows one certificate in `Root` with a new thumbprint, and still nothing in `My`.
- [x] **12.** Uninstall from Settings > Apps; answer No to deleting the clips.\
  **Expected:** The running copy exits; one UAC prompt. `C:\Program Files\Clipjump Rust`, the Start menu entry and the Settings > Apps entry are gone; step 9's second command lists nothing; the Run entry is gone if Run at startup was on.
- [x] **13.** `.\target\release\clipjump-rs.exe`, then in another PowerShell `.\target\release\clipjump-rs.exe --exit; $LASTEXITCODE` (start it with `Start-Process -Wait` if `$LASTEXITCODE` stays empty).\
  **Expected:** The tray icon goes away and the exit code is 0. Running `--exit` again gives 0 too.
- [x] **14.** (Only if you used M9's scripts.) In PowerShell, as yourself: `Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq 'CN=Clipjump Rust local code signing' | Remove-Item -DeleteKey`.\
  **Expected:** The M9 signing key is gone from your own store.

## M11: release pipeline

Steps 1–3 run on this computer; the rest need the branch on GitHub. Set PATH and `CARGO_TARGET_DIR` as for the other milestones (debug builds on C:).

- [x] **1.** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (also with `--features bundled-sqlite` and `--features uiaccess`), `cargo test`, `cargo test --features bundled-sqlite`.\
  **Expected:** No output from fmt, no warnings, every test passes. (Checked 2026-12-18.)
- [x] **2.** `powershell -ExecutionPolicy Bypass -File tools\release\check-imports.ps1 -Exe <release exe>`; then the same on `C:\Windows\System32\cmd.exe`.\
  **Expected:** OK with the DLLs on check-imports.ps1's allowlist, `winhttp.dll` among them; cmd.exe fails, listing the DLLs not allowed. (Checked 2026-12-18.)
- [x] **3.** `tools\release\check.ps1 -Tag v0.7.0` (after `bump.ps1 0.7.0`), and `-Tag v9.9.9`.\
  **Expected:** OK and `target\release-notes.md` holds the 0.7.0 section; v9.9.9 fails, naming the version in `Cargo.toml`. (Checked 2026-12-18.)
- [x] **4.** Push the branch and open a pull request.\
  **Expected:** The CI run is green. Its summary has the sizes of the exe, the exe with UI access, the setup and the zip; the artifact holds `dist\` (zip, setup, `SHA256SUMS.txt`) and `release\clipjump-rs.exe`.
- [ ] **5.** Push a commit with a formatting error (an extra space in a `.rs` file) to the branch.\
  **Expected:** CI goes red at "Format". Revert it; green again.
- [ ] **6.** Actions > Release > Run workflow on the branch, with dry_run ticked.\
  **Expected:** The run makes the `release-files` artifact and no release (the "release" job is skipped).
- [x] **7.** Merge, tag `v0.7.0` on `main` and push the tag.\
  **Expected:** A draft release "Clipjump Rust 0.7.0" with the CHANGELOG's 0.7.0 section, `clipjump-rs-0.7.0-portable.zip`, `clipjump-rs-setup-0.7.0.exe` and `SHA256SUMS.txt`. After downloading them, `Get-FileHash` of each matches its line in `SHA256SUMS.txt`.
- [ ] **8.** Copy the downloaded setup to C: and run `tools\sandbox\test-installer.ps1 -Prepare C:\Temp\cjrs-sbx` with it in `target\installer` (or copy it there first), then open `installer.wsb`.\
  **Expected:** `results.txt` ends with "0 failed".
- [ ] **9.** Install the downloaded setup just for you. About > "Show details"; then in PowerShell `& "$env:LOCALAPPDATA\Programs\Clipjump Rust\clipjump-rs.exe" --version | Out-Host`.\
  **Expected:** The details start with `Build: 0.7.0 (<sha>)`, the first 7 characters of the tagged commit; `--version` prints `Clipjump Rust 0.7.0 (<sha>)`.
- [ ] **10.** In About, click all four links (installed just for you, and again installed for all users).\
  **Expected:** About reads "Clipjump Rust by droidgren" and "Originally made by Avi Aryan in AutoHotkey", with no "unofficial" line, and each link opens in the browser. The exe's Properties > Details shows droidgren as company and in the copyright. Settings > Apps shows the publisher droidgren.
- [x] **11.** Before publishing the draft: tray menu > Check for updates....\
  **Expected:** A note "Checking for updates..." and, within seconds, "Could not check for updates: No release of Clipjump Rust has been published yet." (`cargo test -- --ignored live_check --nocapture` shows the same reply without the app.)
- [ ] **12.** Publish the draft. In 0.7.0, Check for updates. Then exit it, build once with `version = "0.6.9"` in `Cargo.toml` (don't commit that), start that exe with `--data` in a scratch folder, and Check for updates.\
  **Expected:** 0.7.0 says "You have the latest version". The 0.6.9 build says "Version 0.7.0 is available", and "Open the release page" opens the release on GitHub. (0.6.0 itself has no Check for updates.)
- [x] **13.** With no network (Windows Sandbox where GitHub can't be reached, or the network adapter off): Check for updates.\
  **Expected:** Within 10 seconds, "Could not check for updates: Could not connect to GitHub. Check the network connection." (Checked 2026-12-18 in Windows Sandbox.)
- [ ] **14.** Start the app with `--debug` and look at the log.\
  **Expected:** Nothing about an update check until you choose Check for updates; then one "update check:" line with the result.
- [ ] **15.** The split of `src/app.rs`: rerun M2 1–5 (paste mode), M6's Action Mode checks, M7's search-paste checks and M8's Organizer checks.\
  **Expected:** As before.

## M12: privacy and retention

Use a scratch data folder (`--data`) and `--debug`, so your own clips are safe. Parts of steps 3, 4, 6, 11 and 14 ran as a script in Windows Sandbox (2026-12-18), which copied with PowerShell's `Set-Clipboard`.

- [x] **1.** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (also with `--features bundled-sqlite` and `--features uiaccess`), `cargo test`, `cargo test --features bundled-sqlite`, and `tools\release\check-imports.ps1` on the release exe.\
  **Expected:** No output from fmt, no warnings, every test passes, the imports are OK. (Checked 2026-12-18.)
- [ ] **2.** Settings > Privacy...: add the patterns `^secret` and `(` on two lines, and minutes `0`; OK. Then fix them.\
  **Expected:** OK names line 2 of the patterns as not valid, then the minutes (1 to 1440), and the dialog stays open. With them fixed, the summary line in Settings lists the pattern; the file has `never_record = ["^secret"]` and its comments are kept.
- [ ] **3.** With `never_record = ["^secret"]`: copy `secret 1`, then `my secret 1`. Then Action Mode T, copy `secret 3`, copy `hello`.\
  **Expected:** `secret 1` isn't in paste mode or the History window; `my secret 1` is in both. The log says `skipped (never_record #1)` and never the text. `hello` isn't recorded either: `secret 3` didn't use up the one-time stop. (Sandbox: a copy starting with `secret` wasn't recorded, and the log gave only `#1`.)
- [ ] **4.** With `skip_card_numbers = true`: copy `4111 1111 1111 1111`, `4111-1111-1111-1111`, `4111 1111 1111 1112` and `Order 4111111111111111`. Then turn it off and copy the first again.\
  **Expected:** The first two aren't recorded (log: `(card number)`); the third (checksum wrong) and the fourth (more than a number) are. Turned off, it is recorded. (Sandbox: the first and the fourth.)
- [ ] **5.** Hold clip (Action Mode B) on selected text `secret 2`, then Insert.\
  **Expected:** The hold window shows it; Insert gives "Not recorded: it matches pattern 1 of the copies never to record." and records nothing.
- [ ] **6.** `sensitive_apps = ["notepad.exe"]`, `sensitive_minutes = 1`. Copy a word in Notepad; hold Ctrl, V; then wait 2 minutes.\
  **Expected:** The preview's details say "Deleted in 1 min"; the Organizer's position column says "sensitive"; `--list` gives the time; it isn't in History. After the minute (and within 30 s more) it is gone from paste mode, and the clipboard still holds the word. (Sandbox: with `powershell.exe`, from `--list`.)
- [ ] **7.** Copy in Notepad again, fix the clip (Space in paste mode), wait 2 minutes; unfix it.\
  **Expected:** Fixed, it stays; unfixed, it goes within 30 s. A sensitive clip whose time passed while Clipjump Rust was closed is gone right after the next start.
- [ ] **8.** Channel Organizer: make channel 1 with 5 clips, fix the newest, then Alt+Enter on channel 1: keep at most 3.\
  **Expected:** It asks first: "There are 5 clips now. These limits delete 2 clips (the oldest; fixed clips stay)." Yes leaves the fixed clip and the 2 after it, since a fixed clip counts toward the number. The channel's label shows "at most 3", and so does `--list`.
- [ ] **9.** Organizer: Limits... on channel 0, at most 20 and 7 days.\
  **Expected:** The Settings dialog then shows 20 and 7, and the file has `max_clips = 20`, `max_age_days = 7`. Changing them in Settings shows in the Organizer's label.
- [ ] **10.** In Windows Sandbox: copy 3 texts, close Clipjump Rust, set the clock 2 days ahead, start it with `max_age_days = 1`.\
  **Expected:** The 3 clips are gone; the history keeps them (it has `keep_days`).
- [ ] **11.** `keep_session = false`, with a fixed clip in channel 0 and clips in channel 1; restart.\
  **Expected:** Channel 0 has only the fixed clip; channel 1 and the history are unchanged. (Sandbox: channel 0 empty, the history kept.)
- [ ] **12.** `[hotkeys] disable = "Ctrl+Alt+D"`, `incognito = "Ctrl+Alt+I"`. Press each twice; open Action Mode and press I; open the tray menu.\
  **Expected:** Ctrl+Alt+D disables (grey icon) and enables again, also while disabled; Ctrl+Alt+I and Action Mode I toggle incognito, with their toasts. The tray menu shows the keys after Action Mode, Incognito and Disable. Settings' Keys group has both, with their clash checks.
- [ ] **13.** Tray menu > Clear history...: No, then again Yes. Tray menu > Delete all clips... with clips in 2 channels, one fixed: No, then Yes.\
  **Expected:** Each asks with the count, No changes nothing, Yes empties: the history; then every channel, the fixed clip too, while the channels stay. With nothing to delete, a toast says so instead.
- [ ] **14.** Copy `marker-q7z`, then Delete all clips and Clear history. Exit, then `Select-String -Path <data>\data\clipjump-rs.db* -Pattern marker-q7z -Encoding Unicode` and again with `-Encoding UTF8`.\
  **Expected:** No match in `clipjump-rs.db` or `-wal`. (Sandbox: the same with an expired sensitive clip, passed.)
- [ ] **15.** Settings dialog at 100 % and 150 % scaling.\
  **Expected:** Everything fits and nothing overlaps, "Delete after ... days" sits by the clip limit, Tab goes through the fields in order.
- [ ] **16.** Copy a 0.7.0 data folder; start 0.8.0 on it with `--data`; exit; start 0.7.0 on it.\
  **Expected:** 0.8.0 opens it with its clips and history. 0.7.0 then refuses it, saying it was made by a newer Clipjump Rust.
- [ ] **17.** Tray menu > About. Click each link.\
  **Expected:** "Clipjump Rust 0.8.0", "A clipboard manager for Windows.", then "Made by droidgren" over "droidgren.github.io • github.com/droidgren/clipjump-rs", then "Originally made by Avi Aryan" over "github.com/aviaryan/Clipjump", then "Licensed under the Apache License 2.0." and Check for updates. Each link opens its page in the browser.

## M13: power-user paste

Use a scratch data folder (`--data`) and `--debug`, so your own clips are safe. Steps 3–6 without `--paste` ran against a debug copy on 2026-12-18. In PowerShell, run the commands as `.\clipjump-rs ... | Out-Host; $LASTEXITCODE`, so that it waits and shows the exit code.

- [x] **1.** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (also with `--features bundled-sqlite` and `--features uiaccess`), `cargo test`, and `tools\release\check-imports.ps1` on the release exe.\
  **Expected:** No output from fmt, no warnings, every test passes, the imports are OK. (Checked 2026-12-18.)
- [ ] **2.** Settings dialog: Quick paste `Ctrl+Alt`, then `Win+Shift`, then `Ctrl+Alt+Shift` with "the active channel"; OK. Look at the dialog at 100 % and 150 % scaling.\
  **Expected:** `Ctrl+Alt` is refused with the AltGr note and `Win+Shift` with the taskbar note; `Ctrl+Alt+Shift` is saved as `quick_paste = "Ctrl+Alt+Shift"` with its comment kept. The row fits, nothing overlaps, and Tab goes through it in order.
- [ ] **3.** Copy A to E. In Notepad press Ctrl+Alt+Shift+3, then Ctrl+Alt+Shift with numpad 3, then Ctrl+Alt+Shift+9.\
  **Expected:** C is pasted twice; the 9 gives a toast that the channel has no clip 9. Nothing new is recorded, and the log gives the channel and the number only. With the Swedish layout, AltGr+2 still types @.
- [ ] **4.** `quick_paste_channel = 1` with clips in channel 1; Ctrl+Alt+Shift+1. Then disable Clipjump Rust and press Ctrl+Alt+Shift+1 in a program that uses the key.\
  **Expected:** Channel 1's newest clip is pasted. While disabled the key reaches the program; enabled again, quick paste works.
- [ ] **5.** Commands: `--add hello` (0); `"x" | .\clipjump-rs --add -` (0); `--channel 1` (0); `--channel 50` (3); `--paste 7 1` with no channel 7 (3); `--add` (2, with the usage); `--nope` with a command (2); after `--exit`, `--add y` (1, "isn't running").\
  **Expected:** The codes in brackets. Both texts are clips of the active channel; `--channel 1` makes channel 1 active, as Action Mode 1 does. Nothing opens a window. (Debug copy: passed 2026-12-18.)
- [ ] **6.** Fix one clip of channel 1, then `--clear 1`, then `--clear-all 1`. Disable Clipjump Rust and try `--add z`.\
  **Expected:** `--clear` leaves the fixed clip, `--clear-all` empties the channel (it stays), neither asks. Disabled, `--add` gives 4. The `--debug` log names the commands and counts, never the text. (Debug copy: the clears passed 2026-12-18.)
- [ ] **7.** A desktop shortcut whose target is `clipjump-rs.exe --paste active 2`, with a shortcut key; press it in Notepad.\
  **Expected:** The 2nd clip is pasted into Notepad.
- [ ] **8.** Copy A, B, C. Hold Ctrl, V, J, J, release.\
  **Expected:** The header says "Clips 1 to 3 of n, joined" and the preview shows A, B and C on three lines. Released, A, B and C are pasted on three lines, and that text is the newest clip; the next paste mode shows no "Clipboard" entry above it. A, B and C stay.
- [ ] **9.** Copy an image, then a text. Hold Ctrl, V, J. Then V, J, X. Then V, J, J, J... until the oldest clip.\
  **Expected:** J on the text gives "Only text clips join"; X after J cancels and pastes nothing; past the oldest clip, J gives "No older clip". Z with a join changes the format of the joined text; Enter pastes the join and keeps it.
- [ ] **10.** Channel Organizer: select three text clips (Ctrl and a click), Ctrl+J; then select an image and a text, look at the menu.\
  **Expected:** A joined clip, oldest first, is the newest of the channel. With the image, Join says only text clips join. Edit, Move and the like need one clip.
- [ ] **11.** Organizer: Ctrl+F, type `foo bar`; Enter; Esc in the box.\
  **Expected:** Only clips with both words (text, tags or program, any order and case) show, and the label says "n of m clips". Enter moves to the list; Esc in the box clears it and all clips show again.
- [ ] **12.** Organizer: Ctrl+N, type two lines, OK. Select several clips, Delete; No, then Yes. Ctrl+A.\
  **Expected:** The text is the channel's newest clip. Delete with several asks with the count. Ctrl+A selects every clip.
- [ ] **13.** Open Notepad, then the Organizer. Select a clip and press Ctrl+O, keep holding Ctrl, then release. Then do it again from the menu (Open in paste mode).\
  **Expected:** With Ctrl held, the Organizer closes, paste mode opens on that clip in Notepad, and releasing pastes it. From the menu, a toast says the next paste mode starts there, and Ctrl+V in Notepad opens on it.
- [ ] **14.** Copy formatted text in Word, then the Organizer: Alt+Enter on it.\
  **Expected:** The properties box gives the channel and position, when and where it was copied, its size, and the formats (such as Text, HTML Format, Rich Text Format) with their sizes.
- [ ] **15.** Installed for all users (UI access): from a normal PowerShell, `& "C:\Program Files\Clipjump Rust\clipjump-rs.exe" --add x`; then `Start-Process -Wait "C:\Program Files\Clipjump Rust\clipjump-rs.exe" "--add","x"`.\
  **Expected:** The first is refused by Windows (error 740); the second adds the clip. A command from a program without UI access gets exit 1 with the note about UI access.
- [ ] **16.** `trigger = "Ctrl+J"` in the settings file.\
  **Expected:** It is reported as a paste-mode key, and Ctrl+V stays the trigger.
- [ ] **17.** Tray menu > About.\
  **Expected:** "Clipjump Rust 0.9.0".

## M14: polish and accessibility

Use a scratch data folder (`--data`) and `--debug`, so your own clips are safe. Step 9's restart and the swap at start (a staged `clipjump-rs.db.restore`, `--after` waiting for another process, the old database kept) ran against a debug copy on 2026-12-18.

- [x] **1.** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (also with `--features bundled-sqlite` and `--features uiaccess`), `cargo test` (also with `--features bundled-sqlite`), and `tools\release\check-imports.ps1` on the release exe.\
  **Expected:** No output from fmt, no warnings, every test passes, the imports are OK (now with `dwmapi.dll` and `uxtheme.dll`). (Checked 2026-12-18.)
A scripted run in Windows Sandbox (2026-12-18, the released 0.10.0) covered what can be driven without a real keyboard: paste mode can't (the hook ignores injected keys), and the Sandbox runs everything as administrator, so the installed copy never has UI access there. Notes on steps 2–6 and 11 say what it covered; steps 7–9 and 12 passed in full. It found the setup's signing bug and the shared tray menu keys fixed in 0.10.1 (below).

- [ ] **2.** Windows in light mode (Settings > Personalization > Colors > "Choose your app mode": Light), `theme = "system"`. Copy some text, then hold Ctrl and tap V; X; release. Then F in paste mode.\
  **Expected:** The note, the preview (every header color readable: blue, amber for Cancel, red for Delete), the question and the search box are light. The preview's last line says "Copied in <program>, <time> ago".\
  (Sandbox: the note, Action Mode and the Hold clip preview are light; Hold showed 12 lines and "…". Paste mode is still to be checked.)
- [ ] **3.** Switch Windows to Dark while Clipjump Rust runs, with the Channel Organizer open. Paste mode again.\
  **Expected:** The preview is dark at once; the Organizer's title bar and clip list turn dark without reopening it. The search box is dark with light text.\
  (Sandbox: the Organizer's title bar and clip list turned dark at once, and so did the note and Action Mode. The Organizer's Channels list, a list box, stays light. Paste mode and the search box are still to be checked.)
- [ ] **4.** Settings > Appearance...: Light, then Dark, with Windows dark and light. Open the History window, the Organizer, the ignore list and Settings in each.\
  **Expected:** The choice wins over Windows'. In dark, each window has a dark title bar and its lists are dark with light text and readable selection; the rest of the window stays light. Message boxes and About stay light.\
  (Sandbox: as expected for History, the Organizer, the ignore list, Settings, a message box and About, both ways round.)
- [ ] **5.** Appearance: text size 16, lines 3, footer off; OK, OK. Paste mode on a long clip. Then size 5 and lines 0.\
  **Expected:** The preview's text is larger, shows 3 lines and "…", and has no footer line. 5 and 0 are refused with the allowed ranges and the field is selected. The settings file gets an `[appearance]` section.\
  (Sandbox: 5 and 0 refused with the ranges, the field focused, the settings file has the three values, and the Hold clip preview is larger with 3 lines and "…". Paste mode's footer is still to be checked.)
- [ ] **6.** Narrator on (Ctrl+Win+Enter), Notepad in front. Copy something, then hold Ctrl, V, V, release. Repeat with NVDA if installed.\
  **Expected:** The note and each preview are read ("Channel 0, 1 of 3. <text>. Copied in …"); quick V presses read only the newest. The focus stays in Notepad. The `--debug` log says "UI Automation loaded" only with a screen reader running.\
  (Sandbox, with Windows' screen-reader flag and a UI Automation listener instead of Narrator: the log line appears only with the flag; the notes, Action Mode and Hold clip were announced and the focus stayed put. The first announcement after starting was not heard. Narrator, NVDA and paste mode are still to be checked.)
- [x] **7.** Tray > Maintenance > Compact database, with and without the History window open.\
  **Expected:** "Compacting the database..." then "Database compacted: X → Y"; About > "Show details" gives the database's size, which matches. (Sandbox: 840.0 KB → 36.0 KB, and About said 36.0 KB.)
- [x] **8.** Maintenance > Back up...: the offered name is `clipjump-rs-backup-<today>.db` in Documents; save. Back up again to the same file (it asks to replace it).\
  **Expected:** A note says where and how large. The file opens with `clipjump-rs.exe --list --data <a folder with it as data\clipjump-rs.db>`. (Sandbox.)
- [x] **9.** Delete a few clips, then Maintenance > Restore... with the backup. Cancel at the question once, then Yes. Also try a text file renamed to `.db`, and the database in use.\
  **Expected:** The question gives the counts and file name; No changes nothing. Yes: Clipjump Rust restarts, a note says it was restored, the deleted clips are back, and `data\clipjump-rs.db.before-restore` is there. The text file and the database in use are refused with the reason. (Sandbox.)
- [ ] **10.** Installed for all users (UI access): Maintenance > Restore... with a backup.\
  **Expected:** It restarts through File Explorer and paste mode still works in an administrator Notepad.
- [ ] **11.** Settings at 100 % and 150 % scaling: the Appearance... button, and the Appearance dialog.\
  **Expected:** Nothing overlaps or is cut, and Tab goes through the fields in order.\
  (Sandbox, 100 % only: nothing overlaps; Tab goes Colors, text size, lines, footer, OK, Cancel.)
- [x] **12.** Tray menu > About.\
  **Expected:** "Clipjump Rust 0.10.0". (Sandbox.)

## 0.10.1: fixes

- [x] **1.** `tools\sandbox\test-installer.ps1` with the 0.10.1 setup.\
  **Expected:** Every check passes, the new "fresh computer" ones too: the first install for all users on a computer works, leaves no key in `LocalMachine\My` and one trusted root. With the 0.10.0 setup those checks fail (exit code 2, a key left). (Checked 2026-12-18.)
- [x] **2.** Tray menu, then T, then C; tray menu, then F.\
  **Expected:** T opens Maintenance and C compacts; F opens the data folder. Each item has its own underlined letter. (Sandbox, 2026-12-18; `cargo test` also checks the letters are unique.)
- [ ] **3.** Settings > Privacy...: "Never record a copy its program marks as private" is checked. Copy a password from KeePass (or KeePassXC).\
  **Expected:** No note, no new clip; the log says `skipped (Excluded)`.
- [ ] **4.** Uncheck it, OK, OK; copy the password again. Then check it again and delete the clip.\
  **Expected:** The Settings dialog's privacy line says "Copies marked private recorded." The password is recorded and shown like any clip; `clipjump-rs.toml` has `skip_private = false`, and the log's settings line says `skip private false`. (Sandbox, 2026-12-18, without KeePass: text copied from PowerShell with each of the three markers was skipped by default, recorded after `skip_private = false` was saved in the file, and skipped again after `true`; the Settings dialog's line and the Privacy dialog's checkbox followed the file.)

## 0.11.0: password managers in the browser, preview colors

Use a scratch data folder (`--data`) and `--debug`, with `sensitive_minutes = 1`.

- [x] **1.** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.\
  **Expected:** No output from fmt, no warnings, every test passes. (Checked 2026-12-21.)
- [ ] **2.** Settings > Privacy...: type `Bitwarden` and `bitwarden` on two lines under "Sensitive window titles", check "The same for copies made in a browser's extension popup", OK, OK.\
  **Expected:** The dialog has room for every control. The Settings dialog's privacy line ends with "1 sensitive window title; browser popups sensitive." `clipjump-rs.toml` has `sensitive_titles = ["Bitwarden"]` and `sensitive_browser_popups = true`, with its comments kept. The log's settings line says `and 1 titles, popups true` and never the title.
- [ ] **3.** In Chrome, copy a password from Bitwarden's toolbar popup, then from its web vault tab, then from Bitwarden's pop-out window. Hold Ctrl, V.\
  **Expected:** Each one's details say "Deleted in 1 min"; none of them is in History; after the minute (within 30 s more) they are gone.
- [ ] **4.** Copy text from an ordinary page in Chrome, and from Notepad.\
  **Expected:** Recorded as usual, and in History.
- [ ] **5.** Uncheck the popup box, OK, OK; copy from Bitwarden's toolbar popup again.\
  **Expected:** Recorded like any clip: the toolbar popup has no title, so `sensitive_titles` alone doesn't cover it.
- [ ] **6.** Settings > Appearance...: Colors "Light", Preview colors "Dark"; OK, OK. Open paste mode, copy something (the note), and open the search box (F in paste mode).\
  **Expected:** Without a restart, the preview, the note and the search box are dark, and the Settings dialog's title bar is light. `clipjump-rs.toml` has `theme = "light"` and `preview_theme = "dark"`, with its comments kept. (Scripted 2026-12-21 with the settings file: a reload's note was light, then dark after `theme = "dark"`, and dark with `theme = "light"`, `preview_theme = "dark"`, without a restart.)
- [ ] **7.** Preview colors "Like Windows' apps", then switch Windows between light and dark apps (Settings > Personalization > Colors) while Clipjump Rust runs.\
  **Expected:** The next preview follows Windows; the title bars stay light.
- [ ] **8.** Preview colors "Same as Colors".\
  **Expected:** As before 0.11.0: the preview follows Colors.
