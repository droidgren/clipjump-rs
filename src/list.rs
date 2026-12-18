//! `clipjump-rs --list`: prints the clips' metadata, channel by channel
//! (never their contents).
//!
//! The exe is a GUI program, so the shell doesn't wait for it and gives it no
//! console. If stdout is redirected (a pipe or file) that is used; otherwise we
//! attach to the parent's console. In cmd, `start /wait clipjump-rs --list`
//! keeps the prompt from printing first; in PowerShell, pipe it:
//! `.\clipjump-rs --list | Out-Host`.

use std::io::Write;

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_TYPE_UNKNOWN, GetFileType, OPEN_EXISTING,
};
use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::core::w;

use crate::model::{self, ClipMeta, Limits};
use crate::paths::Paths;
use crate::settings::{self, Settings};
use crate::store::Store;
use crate::strings;

/// Prints the list and returns the exit code.
pub fn run(paths: &Paths) -> i32 {
    attach_console();
    let mut out = std::io::stdout().lock();
    let db = paths.db_file();
    let _ = writeln!(out);
    if !db.is_file() {
        let _ = writeln!(out, "No clips yet: {} does not exist.", db.display());
        return 0;
    }
    let store = match Store::open_read_only(&db) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(out, "Cannot open {}: {e}", db.display());
            return 1;
        }
    };
    // Channel 0's limits are the settings; a database older than version 3
    // (read only, so not migrated) has none for the others.
    let mut limits = store.channel_limits().unwrap_or_default();
    if limits.is_empty() {
        limits.push(Limits::default());
    }
    let s = match settings::read_file(&paths.settings_file()) {
        Ok(Some(text)) => settings::parse(&text, &Settings::default()).settings,
        _ => Settings::default(),
    };
    limits[0] = Limits { max_clips: s.max_clips, max_age_days: s.max_age_days };
    let channels = store.channels().and_then(|chs| {
        chs.into_iter()
            .map(|(id, name)| {
                let l = limits.get(id as usize).copied().unwrap_or_default();
                Ok((model::channel_name(id, &name), store.list_channel(id)?, l))
            })
            .collect::<Result<Vec<_>, _>>()
    });
    let channels = match channels {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(out, "Cannot read {}: {e}", db.display());
            return 1;
        }
    };
    let _ = write_list(&mut out, &db.display().to_string(), &channels, &local_time);
    // A version 1 database (read only, so not migrated) has no history yet.
    let (n, bytes) = store.history_stats().unwrap_or((0, 0));
    let _ = writeln!(out);
    let _ = writeln!(out, "{}", strings::list_history(n as usize, &human_size(bytes)));
    0
}

fn write_list(
    out: &mut impl Write,
    db: &str,
    channels: &[(String, Vec<ClipMeta>, Limits)],
    time: &dyn Fn(i64) -> String,
) -> std::io::Result<()> {
    writeln!(out, "{} {} - {db}", strings::APP_NAME, strings::VERSION)?;
    for (n, (name, clips, limits)) in channels.iter().enumerate() {
        if n > 0 {
            writeln!(out)?;
        }
        write_channel(out, n, name, clips, *limits, time)?;
    }
    Ok(())
}

fn write_channel(
    out: &mut impl Write,
    id: usize,
    name: &str,
    clips: &[ClipMeta],
    limits: Limits,
    time: &dyn Fn(i64) -> String,
) -> std::io::Result<()> {
    writeln!(out, "{id} {{{name}}}: {}{}", strings::clip_count(clips.len()), strings::limits_suffix(limits))?;
    if clips.is_empty() {
        return Ok(());
    }
    writeln!(out)?;
    writeln!(out, "{:>5}  {:>6}  {:<19}  {:<5}  {:>9}  source", "#", "id", "copied", "kind", "size")?;
    for (i, c) in clips.iter().enumerate() {
        writeln!(
            out,
            "{:>5}  {:>6}  {:<19}  {:<5}  {:>9}  {}{}{}{}",
            i + 1,
            c.id,
            time(c.created_utc),
            c.kind.label(),
            human_size(c.size),
            c.source_exe.as_deref().unwrap_or("-"),
            if c.fixed { "  [fixed]" } else { "" },
            match c.expires_utc.filter(|_| !c.fixed) {
                Some(t) => format!("  [sensitive: deleted {}]", time(t)),
                None => String::new(),
            },
            if c.tags.is_empty() { String::new() } else { format!("  tags: {}", c.tags) }
        )?;
    }
    Ok(())
}

pub(crate) fn human_size(b: u64) -> String {
    match b {
        0..1024 => format!("{b} B"),
        1024..1_048_576 => format!("{:.1} KB", b as f64 / 1024.0),
        _ => format!("{:.1} MB", b as f64 / 1_048_576.0),
    }
}

/// Unix milliseconds (UTC) as local time, `YYYY-MM-DD HH:MM:SS`.
pub(crate) fn local_time(ms: i64) -> String {
    // FILETIME counts 100 ns intervals since 1601-01-01.
    let ft = (ms.max(0) as u64 + 11_644_473_600_000) * 10_000;
    let ft = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return "?".into();
        }
    }
    let t = local;
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Points stdout and stderr at the parent's console, each unless it is
/// already redirected. Also for `--version` and the commands to the running
/// copy.
pub(crate) fn attach_console() {
    let usable = |which| unsafe {
        GetStdHandle(which).is_ok_and(|h| !h.is_invalid() && !h.0.is_null() && GetFileType(h) != FILE_TYPE_UNKNOWN)
    };
    let missing: Vec<_> = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].into_iter().filter(|&w| !usable(w)).collect();
    if missing.is_empty() {
        return;
    }
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() {
            return;
        }
        if let Ok(con) = CreateFileW(
            w!("CONOUT$"),
            (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        ) {
            for which in missing {
                let _ = SetStdHandle(which, con);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    fn meta(id: i64, kind: Kind, size: u64, src: Option<&str>) -> ClipMeta {
        ClipMeta {
            id,
            channel: 0,
            created_utc: id * 1000,
            kind,
            size,
            preview: "SECRET".into(),
            fixed: false,
            tags: String::new(),
            hash: [0; 16],
            source_exe: src.map(Into::into),
            expires_utc: None,
        }
    }

    #[test]
    fn list_shows_metadata_but_never_contents() {
        let mut fixed = meta(7, Kind::Text, 20, None);
        fixed.fixed = true;
        fixed.tags = "a b".into();
        let clips = vec![meta(12, Kind::Text, 3000, Some("notepad.exe")), fixed];
        let channels = [
            ("Default".to_string(), clips, Limits::default()),
            ("work".to_string(), vec![meta(3, Kind::Image, 9, None)], Limits { max_clips: 5, max_age_days: 2 }),
        ];
        let mut out = Vec::new();
        write_list(&mut out, r"C:\d\clipjump-rs.db", &channels, &|ms| format!("t{ms}")).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.contains("0 {Default}: 2 clips\n"), "{s}");
        assert!(s.contains("\n1 {work}: 1 clip, at most 5, 2 days\n"), "{s}");
        assert!(s.contains("    1       3  t3000"), "{s}");
        assert!(s.contains("    1      12  t12000"), "{s}");
        assert!(s.contains("2.9 KB  notepad.exe"), "{s}");
        assert!(s.contains("20 B  -  [fixed]  tags: a b\n"), "{s}");
        assert!(!s.contains("SECRET"));
    }

    #[test]
    fn empty_list() {
        let mut out = Vec::new();
        write_list(&mut out, "x", &[("Default".into(), vec![], Limits::default())], &|_| String::new()).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.ends_with("0 {Default}: 0 clips\n"), "{s}");
    }

    #[test]
    fn sizes() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(5 * 1_048_576), "5.0 MB");
    }

    #[test]
    fn local_time_format() {
        let s = local_time(0);
        assert_eq!(s.len(), 19, "{s}");
        assert!(s.starts_with("1970-01-01") || s.starts_with("1969-12-31"), "{s}");
    }
}
