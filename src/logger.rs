//! A small file logger, on only with `--debug`.
//!
//! Lines go to `data\clipjump-rs.log` and to `OutputDebugStringW`. The file is
//! appended to across runs and rotated to `.old.log` once it passes 4 MB.
//! Must never be called from the keyboard-hook callback (it locks and does I/O).

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::PCWSTR;

const ROTATE_BYTES: u64 = 4 * 1024 * 1024;

static LOG: OnceLock<Mutex<File>> = OnceLock::new();

/// `dlog!("x = {x}")`: writes a line if `--debug` is on; otherwise costs one atomic load.
#[macro_export]
macro_rules! dlog {
    ($($t:tt)*) => {
        if $crate::logger::enabled() {
            $crate::logger::write(format_args!($($t)*));
        }
    };
}

pub fn enabled() -> bool {
    LOG.get().is_some()
}

pub fn init(path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    if fs::metadata(path).map(|m| m.len() > ROTATE_BYTES).unwrap_or(false) {
        let _ = fs::rename(path, path.with_extension("old.log"));
    }
    let f = OpenOptions::new().create(true).append(true).open(path)?;
    let _ = LOG.set(Mutex::new(f));
    Ok(())
}

pub fn write(args: fmt::Arguments) {
    let Some(m) = LOG.get() else { return };
    let t = unsafe { GetLocalTime() };
    let thread = std::thread::current();
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} [{}] {}\r\n",
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond,
        t.wMilliseconds,
        thread.name().unwrap_or("?"),
        args
    );
    if let Ok(mut f) = m.lock() {
        let _ = f.write_all(line.as_bytes());
    }
    let w = crate::wide::to_wide(&format!("clipjump-rs: {line}"));
    unsafe { OutputDebugStringW(PCWSTR(w.as_ptr())) };
}
