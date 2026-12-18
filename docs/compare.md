# Comparison with the reference Clipjump

The same steps, run once in the original Clipjump 12.5 and once in Clipjump Rust, to check that paste mode behaves the same. Compare what each program does: which clip it shows, what it pastes, the order of the clips. Wording, colors and window layouts differ by design. The known differences are listed at the end; anything else that differs is a bug or a decision to make.

Steps 1–16 cover one channel (M5); steps 17–27 cover channels, Action Mode, PitSwap and one-time stop (M6).

## Setup

Run only one of the two programs at a time; both react to Ctrl+V.

1. Exit your own Clipjump (tray menu > Exit). Restart it when you are done.
2. Make a fresh reference copy of the program files, without your clips and settings:

   ```bat
   :: cmd
   robocopy D:\Tools\Clipjump_12.5_x64 %TEMP%\cj-ref /E /XD cache /XF settings.ini
   ```

   ```powershell
   # PowerShell
   robocopy D:\Tools\Clipjump_12.5_x64 $env:TEMP\cj-ref /E /XD cache /XF settings.ini
   ```

   If you changed `ClipjumpCustom.ini`, put back the unchanged one from the release zip.
3. Open Notepad with an empty document and type these three lines (the third has two spaces at each end):

   ```text
   first line. SECOND line
   a-b
     padded text  
   ```

   Below them, leave a few empty lines for the pastes. Have a fourth line ready to copy later: `fourth`.
4. Run the reference (`%TEMP%\cj-ref\Clipjump_x64.exe`) and go through the steps, writing down what you see in the table at the end. Exit it, then run Clipjump Rust from an empty data folder and go through the same steps:

   ```bat
   :: cmd
   clipjump-rs.exe --data %TEMP%\cjrs-compare
   ```

   ```powershell
   # PowerShell
   .\clipjump-rs.exe --data $env:TEMP\cjrs-compare
   ```

   To repeat a run, delete `%TEMP%\cj-ref\cache` and `%TEMP%\cjrs-compare` first.

"Hold Ctrl, V, V" means: hold Ctrl down, tap V twice, keep holding Ctrl. "Release" means: let go of Ctrl. Paste into an empty line each time.

## Steps

1. **Copy.** Select line 1 without its line break and press Ctrl+C. Do the same with line 2, then line 3 (with its spaces).\
   Write down: the number of clips (tray tooltip).
2. **Newest clip.** Hold Ctrl, V. Release.\
   Write down: the clip shown and what was pasted.
3. **Cycle.** Hold Ctrl, V, V. Release.\
   Write down: the clip shown at the first V (the clip pasted last, with PreserveClipPos), the clip shown at the second V, and what was pasted.
4. **Formats.** Hold Ctrl, V, V. Then Z, Z, Z, watching the preview after each Z. Release.\
   Write down: the format named after each Z, whether the preview shows the formatted text, and what was pasted.
5. **The format stays.** Hold Ctrl, V.\
   Write down: the format shown. Then Z until no format is shown, and release. Write down what was pasted.
6. **Trim.** Hold Ctrl, V, A (the newest clip, `  padded text  `). Z, Z (no formatting / Trim formatting). Release.\
   Write down: what was pasted, with or without the spaces. Then Hold Ctrl, V, Z until no format is shown, X, release (nothing pasted).
7. **Common Formats and Regex replace.** Hold Ctrl, V, then V or C until `a-b` is shown. Z until Common Formats. Release.\
   In the window that opens, choose Regex replace. Reference: type `-` on the first line of its field and `_` on the second. Clipjump Rust: type `-` in Search for and `_` in Replace with. Paste.\
   Write down: what was pasted (`a_b` in both is the M5 check).
8. **Fix.** Hold Ctrl, V, then V or C until clip 3 (`first line. SECOND line`) is shown. Space. Watch the preview. X, release (nothing pasted).\
   Copy `fourth`. Hold Ctrl, V, and walk through all clips with V, then X, release.\
   Write down: the order of the clips, and the number of the fixed clip.
9. **Move to the top.** Hold Ctrl, V, then V or C until clip 4 is shown. Q. Watch the preview. X, release.\
   Hold Ctrl, V, and walk through all clips with V, then X, release.\
   Write down: the order of the clips, and where the fixed clip is.
10. **Unfix.** Hold Ctrl, V, then V or C until the fixed clip is shown. Space. X, release.\
    Write down: whether the preview said it is no longer fixed.
11. **To the clipboard.** Hold Ctrl, V, then V or C until clip 2 is shown. S.\
    Write down: what happened to paste mode and what note appeared. Then tap Ctrl+V quickly and write down what was pasted, and the number of clips.
12. **Multi-paste.** Hold Ctrl, V, A. Enter. V. Enter. Release.\
    Write down: what each Enter pasted, what the preview showed after it, and what happened at the release.
13. **Tags.** Hold Ctrl, V, A. T. Type `work notes` and press OK. Hold Ctrl, V, A.\
    Write down: whether the preview shows the tags. X, release.
14. **Export.** Hold Ctrl, V, A. E.\
    Write down: the file that was written, where, and what is in it.
15. **Help.** Hold Ctrl, V. F1. F1 again. X, release.\
    Write down: what F1 showed and hid.
16. **Pop.** Hold Ctrl, V, A. Hold Shift and release Ctrl.\
    Write down: what was pasted and the number of clips.

### Channels

"Action Mode" means: press Ctrl+Shift+A. Write down which channel is active (the tray tooltip) after each step.

17. **Action Mode.** Open Action Mode. Then Esc.\
    Write down: the keys it lists, and whether Esc closes it.
18. **A channel that doesn't exist.** Action Mode, 5.\
    Write down: the note.
19. **New channel.** Action Mode, 1. Copy `fourth`. Hold Ctrl, V.\
    Write down: the note at 1, the channel the copy went to, and what paste mode shows. X, release.
20. **Up and Down.** Hold Ctrl, V. Up. Up. Down. X, release.\
    Write down: the channel and clip shown after each key, whether it wraps, and the active channel afterwards.
21. **Move.** In channel 0, Hold Ctrl, V, then V until the oldest clip is shown. X, X, X (Move). Release. Choose channel 1.\
    Write down: the title after each X, the window that opened and what it listed, the note, and the clips in channels 0 and 1.
22. **Copy.** Hold Ctrl, V. X four times (Copy). Release. Choose channel 0.\
    Write down: the note, and whether the clip is in both channels, fixed mark and tags included.
23. **Delete all.** In channel 1, Hold Ctrl, V. X five times. Release. Answer No. Then the same again, answering Yes.\
    Write down: the title at the fifth X, the question, and the clips left after each answer.
24. **Protected channel.** Rename channel 1 to `_secret`. Reference: Action Mode, O (Channel Organizer), select channel 1, F2. Clipjump Rust: Action Mode, 1, then Action Mode, R. Make channel 1 active and copy line 2.\
    Write down: the sound and the question. Answer No. Copy line 2 again and answer Yes; copy line 3 and press Insert.\
    Write down: where each copy went.
25. **PitSwap.** Rename channel 1 to `pit` as in step 24. Action Mode, 0. Action Mode, P. Action Mode, P.\
    Write down: the note and the active channel after each P.
26. **One-time stop.** Action Mode, T. Copy line 1. Copy line 2.\
    Write down: the note at T, the tray icon, and which copies were recorded.
27. **Disabled.** Tray menu > Disable. Action Mode, D.\
    Write down: whether Action Mode opens while disabled, and what D does.

## Results

| Step | Reference Clipjump | Clipjump Rust | Same? |
|---|---|---|---|
| 1 | | | |
| 2 | | | |
| 3 | | | |
| 4 | | | |
| 5 | | | |
| 6 | | | |
| 7 | | | |
| 8 | | | |
| 9 | | | |
| 10 | | | |
| 11 | | | |
| 12 | | | |
| 13 | | | |
| 14 | | | |
| 15 | | | |
| 16 | | | |
| 17 | | | |
| 18 | | | |
| 19 | | | |
| 20 | | | |
| 21 | | | |
| 22 | | | |
| 23 | | | |
| 24 | | | |
| 25 | | | |
| 26 | | | |
| 27 | | | |

## Known differences

These differ by design (PLAN.md decisions 14–19); they don't count as a mismatch.

- **Wording and look:** the preview, the notes and the windows have their own text and layout. Since M14 the preview is light or dark as Windows' apps are (`theme`), and has a last line with the program and how long ago (`preview_footer`).
- **Format names:** the original's "NoFormatting" is "Trim formatting" here.
- **Regex replace** has separate Search for and Replace with fields, where the original reads both from one two-line field.
- **A formatted paste is plain text.** With no format, the clip is pasted with its formatting, as in the original.
- **Formats change text clips only;** an image or file clip is pasted unchanged, with a note in the preview.
- **After a multi-paste, releasing Ctrl closes paste mode quietly;** the original shows "Cancelled".
- **During a multi-paste, Common Formats pastes the clip unchanged on Enter;** the window opens only when you release Ctrl.
- **E writes a plain file** (`Documents\Clipjump Rust export N.txt`, or `.png` for an image) instead of the original's `Documents\exportN.cj`.
- **Renaming a channel** is R in Action Mode, or F2 in the Channel Organizer.
- **The Move/Copy window** also lists "(a new channel)" and selects the next channel.
- **Action Mode** has 0–9, P, T, D, I, R, E, H, O, B, C, X, F, L, F2 and Esc, plus the channel list; I (incognito, M12) is new; M (plugin manager) and U (sync the clipboard) are dropped. Ctrl+Shift+A again closes it.
- **Questions** (Action Mode, Delete all, a protected channel) show in the preview popup and catch only their own keys; Esc always means No or Close.
- **T again cancels a one-time stop** in Clipjump Rust, and the tray icon is grey while one is on.
- **Editing a clip (H) doesn't wait for the editor:** each save of the file changes the clip, and edited text is plain text. The editors are settings (`text_editor`, `image_editor`).
- **Hold clip:** Ctrl+V while it shows opens paste mode on its "Clipboard" entry; a quick tap pastes it as in the original.
- **C, X and F in Action Mode work in File Explorer and on the desktop only;** elsewhere a note says so, where the original sent Ctrl+C or Alt+D to the window.
- **The ignore list** also takes window classes and the window in front, and Ctrl+V there is a normal paste; its window picks a window by a click.
- **The Channel Organizer** got its search box, New clip (Ctrl+N), clip properties and "open in paste mode" in M13. Its Find filters the list as you type instead of jumping to a match; Properties lists the stored formats with their sizes; Ctrl+O opens paste mode on the clip only while Ctrl is held, and otherwise the next paste mode starts on it. Several clips can be selected, for Delete and Join.
- **The `WM_COPYDATA` API** isn't carried over. Command-line options talk to the running copy instead (`--paste`, `--add`, `--channel`, `--clear`, `--clear-all`, M13); the API's other calls, such as reading clips, have none.
- **Quick paste** (M13) and **J** (join clips in paste mode) are new; hotPaste's hotstrings are not carried over.
- **`WinForPasteMode`** (paste mode on Win+V) is not carried over: Win+V stays Windows' clipboard history. Win shortcuts (`winClipjump`) are `win_shortcuts`.
