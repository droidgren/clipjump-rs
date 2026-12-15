//! Run at startup (PLAN.md §4): a value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//!
//! It is rewritten with the current exe path at every start while the setting
//! is on, so a portable copy that was moved keeps starting. When the setting is
//! off, the value is removed only if it points at this exe: another copy in
//! another folder may have its own reasons to start.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, w};

use crate::wide::to_wide;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("clipjump-rs");

/// The command line Windows runs at logon: the exe, plus `--data` if this run
/// was given one, so the same data is used.
pub fn command_line(exe: &Path, data: Option<&Path>) -> String {
    let mut s = quote(&exe.to_string_lossy());
    if let Some(d) = data {
        s.push_str(" --data ");
        s.push_str(&quote(&d.to_string_lossy()));
    }
    s
}

/// Quotes a path for a command line. A trailing backslash would escape the
/// closing quote, so it is doubled.
fn quote(p: &str) -> String {
    if p.ends_with('\\') { format!("\"{p}\\\"") } else { format!("\"{p}\"") }
}

/// True if `value` (a Run entry) starts this exe.
fn is_ours(value: &str, exe: &Path) -> bool {
    let want = quote(&exe.to_string_lossy()).to_lowercase();
    value.trim_start().to_lowercase().starts_with(&want)
}

fn check(e: WIN32_ERROR) -> Result<(), String> {
    if e == ERROR_SUCCESS { Ok(()) } else { Err(windows::core::Error::from(e.to_hresult()).message()) }
}

/// The current Run entry, if any.
fn read() -> Result<Option<String>, String> {
    let mut buf = vec![0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let e = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            VALUE_NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if e == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check(e)?;
    let len = (bytes as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]);
    Ok(Some(s.trim_end_matches('\0').to_string()))
}

/// Makes the Run entry match the setting `on`.
pub fn apply(on: bool, exe: &Path, data: Option<&Path>) -> Result<(), String> {
    let current = read()?;
    if on {
        let cmd = command_line(exe, data);
        if current.as_deref() == Some(cmd.as_str()) {
            return Ok(());
        }
        let wide = to_wide(&cmd);
        crate::dlog!("run at startup: on");
        check(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                VALUE_NAME,
                REG_SZ.0,
                Some(wide.as_ptr().cast()),
                (wide.len() * 2) as u32,
            )
        })
    } else {
        match current {
            Some(v) if is_ours(&v, exe) => {
                crate::dlog!("run at startup: off");
                check(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE_NAME) })
            }
            Some(_) => {
                crate::dlog!("run at startup: off; the Run entry starts another copy and is left alone");
                Ok(())
            }
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines() {
        let exe = Path::new(r"D:\Tools\clipjump-rs\clipjump-rs.exe");
        assert_eq!(command_line(exe, None), r#""D:\Tools\clipjump-rs\clipjump-rs.exe""#);
        assert_eq!(
            command_line(exe, Some(Path::new(r"E:\my data"))),
            r#""D:\Tools\clipjump-rs\clipjump-rs.exe" --data "E:\my data""#
        );
        assert_eq!(
            command_line(exe, Some(Path::new(r"E:\"))),
            r#""D:\Tools\clipjump-rs\clipjump-rs.exe" --data "E:\\""#
        );
    }

    #[test]
    fn ours_or_another_copy() {
        let exe = Path::new(r"D:\Tools\clipjump-rs\clipjump-rs.exe");
        assert!(is_ours(r#""d:\tools\CLIPJUMP-RS\clipjump-rs.exe""#, exe));
        assert!(is_ours(r#""D:\Tools\clipjump-rs\clipjump-rs.exe" --data "E:\x""#, exe));
        assert!(!is_ours(r#""C:\Other\clipjump-rs.exe""#, exe));
        assert!(!is_ours("", exe));
    }
}
