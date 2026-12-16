//! Editing a clip in an external editor (H in paste mode, Ctrl+H in the
//! Organizer and the History window; PLAN.md §1.2).
//!
//! The clip is written to a file in `%TEMP%\clipjump-rs-edit`, and the editor
//! (`text_editor`, or `image_editor` for an image) opens it. The app doesn't
//! wait for the editor, as the original did: Windows 11's Notepad and Paint
//! hand the file to a running copy and exit at once. Instead the file is
//! watched, and **every save replaces the clip** (the worker reads the file).
//! A watch ends when the editor that was started exits after running for a
//! while, when the same clip is edited again, or when the app exits. The
//! folder is emptied at startup and at exit, so clip text doesn't stay behind.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

use crate::capture::{self, NotText};
use crate::dlog;
use crate::wide::to_wide;

/// An editor that exits sooner than this handed the file to another process.
const HANDOFF: Duration = Duration::from_secs(3);
/// The most edits watched at once; the oldest is dropped.
const MAX_WATCHES: usize = 16;
/// Larger text files aren't read back (or copied by Copy file data).
pub const MAX_TEXT_FILE: u64 = 32 * 1024 * 1024;

/// What is being edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Clip(i64),
    History(i64),
}

/// A save to apply: read `path` into `target`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub target: Target,
    pub path: PathBuf,
    pub image: bool,
}

struct Watch {
    target: Target,
    path: PathBuf,
    image: bool,
    stamp: Option<(SystemTime, u64)>,
    /// The editor started, until it exits.
    process: Option<HANDLE>,
    started: Instant,
}

impl Watch {
    fn close(&mut self) {
        if let Some(h) = self.process.take() {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

/// The edits being watched.
#[derive(Default)]
pub struct Edits {
    list: Vec<Watch>,
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Writes `bytes` to the target's file, for `launch`. An earlier edit of
    /// the same target stops being watched first, so the new file isn't
    /// taken for a save.
    pub fn prepare(&mut self, target: Target, image: bool, bytes: &[u8]) -> Result<PathBuf, String> {
        if let Some(i) = self.list.iter().position(|w| w.target == target) {
            let mut old = self.list.remove(i);
            old.close();
            if old.image != image {
                let _ = std::fs::remove_file(&old.path);
            }
        }
        let dir = folder();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join(file_name(target, image));
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }

    /// Watches the file of a `launch`ed editor.
    pub fn watch(&mut self, target: Target, path: PathBuf, image: bool, process: Option<HANDLE>) {
        if let Some(i) = self.list.iter().position(|w| w.target == target) {
            let mut old = self.list.remove(i);
            old.close();
        }
        if self.list.len() >= MAX_WATCHES {
            let mut old = self.list.remove(0);
            old.close();
            let _ = std::fs::remove_file(&old.path);
        }
        dlog!("editing {target:?}: watching {}", path.display());
        self.list.push(Watch { target, stamp: stamp(&path), path, image, process, started: Instant::now() });
    }

    /// Files saved since the last poll. Watches whose editor has closed end
    /// here, after a last look at their file.
    pub fn poll(&mut self) -> Vec<Saved> {
        let mut saved = Vec::new();
        let mut i = 0;
        while i < self.list.len() {
            let w = &mut self.list[i];
            let exited = w.process.is_some_and(|h| unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0);
            let now = stamp(&w.path);
            if now.is_some() && now != w.stamp {
                w.stamp = now;
                saved.push(Saved { target: w.target, path: w.path.clone(), image: w.image });
            }
            if exited {
                w.close();
                if w.started.elapsed() >= HANDOFF {
                    dlog!("editing {:?}: the editor closed", w.target);
                    // The worker reads the file later; it is deleted at exit.
                    self.list.remove(i);
                    continue;
                }
                dlog!("editing {:?}: the editor handed the file on; watching until exit", w.target);
            }
            i += 1;
        }
        saved
    }

    /// Stops watching an edit whose clip is gone.
    pub fn forget(&mut self, target: Target) {
        if let Some(i) = self.list.iter().position(|w| w.target == target) {
            let mut w = self.list.remove(i);
            w.close();
            let _ = std::fs::remove_file(&w.path);
        }
    }
}

impl Drop for Edits {
    /// The files stay: `clean` deletes them at exit.
    fn drop(&mut self) {
        for w in &mut self.list {
            w.close();
        }
    }
}

/// The folder of the files being edited.
fn folder() -> PathBuf {
    std::env::temp_dir().join("clipjump-rs-edit")
}

/// Deletes the files left by an earlier run (or this one, at exit).
pub fn clean() {
    let dir = folder();
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    for e in entries.flatten() {
        let _ = std::fs::remove_file(e.path());
    }
    let _ = std::fs::remove_dir(&dir);
}

/// The file name, which the editor shows in its title.
pub fn file_name(target: Target, image: bool) -> String {
    let ext = if image { "png" } else { "txt" };
    match target {
        Target::Clip(id) => format!("Clipjump Rust clip {id}.{ext}"),
        Target::History(id) => format!("Clipjump Rust history {id}.{ext}"),
    }
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Opens `file` in `editor` (a program name or path). Returns the editor's
/// process, if Windows started one. The shell may run a message loop: call it
/// with the app state released.
pub fn launch(editor: &str, file: &Path) -> Result<Option<HANDLE>, String> {
    let exe = to_wide(editor);
    let params = to_wide(&format!("\"{}\"", file.display()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| format!("cannot start {editor}: {}", e.message()))?;
    Ok((!info.hProcess.is_invalid()).then_some(info.hProcess))
}

/// The text of a text file: UTF-8 or UTF-16 with a BOM, else the ANSI code
/// page. An error for a binary file or one too large.
pub fn read_text_file(path: &Path) -> Result<String, String> {
    let len = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?.len();
    if len > MAX_TEXT_FILE {
        return Err(format!("{} is larger than {} MB", path.display(), MAX_TEXT_FILE >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match capture::file_text(&bytes) {
        Ok(t) => Ok(t),
        Err(NotText::Binary) => Err(format!("{} is not a text file", path.display())),
        Err(NotText::Unknown) => ansi(&bytes).ok_or_else(|| format!("{} is not a text file", path.display())),
    }
}

/// Text in the system's ANSI code page.
fn ansi(bytes: &[u8]) -> Option<String> {
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let n = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, None) };
    if n <= 0 {
        return None;
    }
    let mut buf = vec![0u16; n as usize];
    let n = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut buf)) };
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(file_name(Target::Clip(7), false), "Clipjump Rust clip 7.txt");
        assert_eq!(file_name(Target::Clip(7), true), "Clipjump Rust clip 7.png");
        assert_eq!(file_name(Target::History(3), false), "Clipjump Rust history 3.txt");
    }

    #[test]
    fn reads_text_files() {
        let dir = std::env::temp_dir().join(format!("clipjump-rs-edit-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        std::fs::write(&f, "h\u{e9}llo\r\nworld").unwrap();
        assert_eq!(read_text_file(&f).unwrap(), "h\u{e9}llo\r\nworld");
        std::fs::write(&f, [0xEF, 0xBB, 0xBF, b'x']).unwrap();
        assert_eq!(read_text_file(&f).unwrap(), "x");
        std::fs::write(&f, b"bin\0").unwrap();
        assert!(read_text_file(&f).unwrap_err().contains("not a text file"));
        // Not UTF-8: read in the ANSI code page, which has some letter for 0xE9.
        std::fs::write(&f, b"caf\xe9").unwrap();
        let t = read_text_file(&f).unwrap();
        assert!(t.starts_with("caf") && t.chars().count() == 4, "{t:?}");
        assert!(read_text_file(&dir.join("missing.txt")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
