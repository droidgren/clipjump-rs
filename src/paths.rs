//! Where settings and data live (PLAN.md §6).
//!
//! 1. `--data <dir>` wins.
//! 2. Portable: if `<exe dir>\clipjump-rs.toml` exists, or the exe folder is
//!    writable, everything goes next to the exe. Never for the installed
//!    variant (the `uiaccess` feature, under Program Files): an
//!    administrator could write there, and other users would share the data.
//! 3. Otherwise `%APPDATA%\clipjump-rs\`.
//!
//! The layout below the root is the same in all three cases:
//! `clipjump-rs.toml` and `data\` (database `clipjump-rs.db`, log).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "clipjump-rs.toml";
const APPDATA_DIR: &str = "clipjump-rs";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Portable,
    AppData,
    Override,
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub mode: Mode,
    pub root: PathBuf,
}

impl Paths {
    pub fn settings_file(&self) -> PathBuf {
        self.root.join(SETTINGS_FILE)
    }
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }
    pub fn log_file(&self) -> PathBuf {
        self.data_dir().join("clipjump-rs.log")
    }
    pub fn db_file(&self) -> PathBuf {
        self.data_dir().join("clipjump-rs.db")
    }
}

/// Resolves the paths for this run. Touches the disk only to test whether the
/// exe folder is writable (a temporary file, created and deleted at once).
pub fn resolve(override_dir: Option<&Path>) -> Result<Paths, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot find the program's own path: {e}"))?;
    let exe_dir = exe.parent().ok_or("The program's path has no folder")?.to_path_buf();
    let override_abs = match override_dir {
        Some(d) => Some(std::path::absolute(d).map_err(|e| format!("Invalid --data folder: {e}"))?),
        None => None,
    };
    choose(
        override_abs,
        &exe_dir,
        cfg!(feature = "uiaccess"),
        || exe_dir.join(SETTINGS_FILE).is_file(),
        || dir_is_writable(&exe_dir),
        std::env::var_os("APPDATA").map(PathBuf::from),
    )
}

/// The decision, without I/O, so it can be unit-tested. The probes are lazy so
/// the writability test is skipped when it isn't needed.
fn choose(
    override_dir: Option<PathBuf>,
    exe_dir: &Path,
    installed: bool,
    has_settings: impl FnOnce() -> bool,
    writable: impl FnOnce() -> bool,
    appdata: Option<PathBuf>,
) -> Result<Paths, String> {
    if let Some(root) = override_dir {
        return Ok(Paths { mode: Mode::Override, root });
    }
    if !installed && (has_settings() || writable()) {
        return Ok(Paths { mode: Mode::Portable, root: exe_dir.to_path_buf() });
    }
    match appdata {
        Some(a) if !a.as_os_str().is_empty() => Ok(Paths { mode: Mode::AppData, root: a.join(APPDATA_DIR) }),
        _ => Err(format!(
            "The program folder {} is not writable and %APPDATA% is not set.\n\nUse --data <folder>.",
            exe_dir.display()
        )),
    }
}

/// Creates and deletes a uniquely named file in `dir`.
pub fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".clipjump-rs-write-test-{}", std::process::id()));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            // A stale probe from a crashed run with the same PID: clean it up and retry once.
            fs::remove_file(&probe).is_ok() && dir_is_writable(dir)
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> PathBuf {
        PathBuf::from(r"D:\Tools\clipjump-rs")
    }
    fn appdata() -> Option<PathBuf> {
        Some(PathBuf::from(r"C:\Users\u\AppData\Roaming"))
    }

    #[test]
    fn override_wins_without_probing() {
        let p = choose(Some(r"E:\t".into()), &exe(), false, || panic!(), || panic!(), appdata()).unwrap();
        assert_eq!(p.mode, Mode::Override);
        assert_eq!(p.settings_file(), PathBuf::from(r"E:\t\clipjump-rs.toml"));
        assert_eq!(p.log_file(), PathBuf::from(r"E:\t\data\clipjump-rs.log"));
        assert_eq!(p.db_file(), PathBuf::from(r"E:\t\data\clipjump-rs.db"));
    }

    #[test]
    fn existing_settings_means_portable_even_if_read_only() {
        let p = choose(None, &exe(), false, || true, || panic!("not probed"), appdata()).unwrap();
        assert_eq!(p.mode, Mode::Portable);
        assert_eq!(p.root, exe());
    }

    #[test]
    fn writable_exe_dir_means_portable() {
        let p = choose(None, &exe(), false, || false, || true, appdata()).unwrap();
        assert_eq!(p.mode, Mode::Portable);
    }

    #[test]
    fn read_only_falls_back_to_appdata() {
        let p = choose(None, &exe(), false, || false, || false, appdata()).unwrap();
        assert_eq!(p.mode, Mode::AppData);
        assert_eq!(p.root, PathBuf::from(r"C:\Users\u\AppData\Roaming\clipjump-rs"));
        assert_eq!(p.data_dir(), PathBuf::from(r"C:\Users\u\AppData\Roaming\clipjump-rs\data"));
    }

    #[test]
    fn installed_is_never_portable() {
        let p = choose(None, &exe(), true, || panic!("not probed"), || panic!("not probed"), appdata()).unwrap();
        assert_eq!(p.mode, Mode::AppData);
        assert_eq!(p.root, PathBuf::from(r"C:\Users\u\AppData\Roaming\clipjump-rs"));
        let p = choose(Some(r"E:\t".into()), &exe(), true, || panic!(), || panic!(), appdata()).unwrap();
        assert_eq!(p.mode, Mode::Override);
    }

    #[test]
    fn no_appdata_is_an_error() {
        assert!(choose(None, &exe(), false, || false, || false, None).is_err());
        assert!(choose(None, &exe(), false, || false, || false, Some(PathBuf::new())).is_err());
    }

    #[test]
    fn writable_probe_on_real_dir() {
        let dir = std::env::temp_dir().join(format!("clipjump-rs-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(dir_is_writable(&dir));
        // The probe file is gone afterwards.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir(&dir).unwrap();
        assert!(!dir_is_writable(&dir.join("missing")));
    }
}
