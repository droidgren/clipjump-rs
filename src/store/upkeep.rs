//! Database upkeep (PLAN.md decision 25): Compact, Back up and Restore, from
//! the tray menu's Maintenance.
//!
//! - **Compact** is `VACUUM`: the file shrinks to what it holds, and free
//!   pages (where clips deleted before 0.8.0 may still be, see decision 23)
//!   are gone.
//! - **Back up** is `VACUUM INTO`, a consistent copy without free pages,
//!   made while the app runs (SQLite 3.27 or later).
//! - **Restore** checks the chosen file, copies it next to the database as
//!   `clipjump-rs.db.restore` (with `VACUUM INTO` again, so a `-wal` beside
//!   it is included), and the app restarts. At the next start, before the
//!   database is opened, `finish_restore` keeps the old database as
//!   `clipjump-rs.db.before-restore` and puts the copy in its place.

use std::fs;
use std::path::{Path, PathBuf};

use super::sqlite::{self, Access, Db, Error, Result};
use super::{SCHEMA_VERSION, Store, newer_schema};

/// `VACUUM INTO` came with SQLite 3.27.0.
pub const BACKUP_MIN_VERSION: i32 = 3_027_000;

/// What a backup holds, for the question before restoring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupInfo {
    pub channels: i64,
    pub clips: i64,
    pub history: i64,
}

impl Store {
    /// `VACUUM`, then a checkpoint so the `-wal` file is emptied too.
    pub fn compact(&self) -> Result<()> {
        self.db.exec("VACUUM")?;
        let _ = self.checkpoint();
        Ok(())
    }

    /// A copy of the database at `to`, which must not exist.
    pub fn backup_to(&self, to: &Path) -> Result<()> {
        vacuum_into(&self.db, to)
    }
}

/// Whether this SQLite can back up and restore.
pub fn can_backup() -> bool {
    sqlite::version_number().is_ok_and(|n| n >= BACKUP_MIN_VERSION)
}

fn vacuum_into(db: &Db, to: &Path) -> Result<()> {
    if !can_backup() {
        let v = sqlite::version().unwrap_or_default();
        return Err(Error::other(format!("Windows' SQLite is version {v}; backups need 3.27 or later")));
    }
    let path = to.to_str().ok_or_else(|| Error::other(format!("{} is not a valid path", to.display())))?;
    let mut s = db.prepare("VACUUM INTO ?1")?;
    s.bind_text(1, path)?;
    s.run()
}

/// Opens `path` for reading and checks that it is a Clipjump Rust database
/// this version can use, whole.
fn open_backup(path: &Path) -> Result<Db> {
    let db = Db::open(path, Access::ReadOnly)?;
    let v = db.query_i64("PRAGMA user_version")?;
    if v > SCHEMA_VERSION {
        return Err(newer_schema(v));
    }
    let tables = db.query_i64(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN ('channel', 'clip', 'clip_format')",
    )?;
    if v < 1 || tables < 3 {
        return Err(Error::other("it isn't a Clipjump Rust database"));
    }
    let mut s = db.prepare("PRAGMA quick_check")?;
    let ok = s.step()? && s.col_text(0).as_deref() == Some("ok");
    drop(s);
    if !ok {
        return Err(Error::other("the file is damaged (quick_check failed)"));
    }
    Ok(db)
}

/// Checks a backup and counts what it holds.
pub fn inspect(path: &Path) -> Result<BackupInfo> {
    let db = open_backup(path)?;
    let has_history = db.query_i64("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'history'")? > 0;
    Ok(BackupInfo {
        channels: db.query_i64("SELECT count(*) FROM channel")?,
        clips: db.query_i64("SELECT count(*) FROM clip")?,
        history: if has_history { db.query_i64("SELECT count(*) FROM history")? } else { 0 },
    })
}

/// `db` with `suffix` added to its file name.
fn with_suffix(db: &Path, suffix: &str) -> PathBuf {
    let mut s = db.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Where a restore waits for the next start.
pub fn staged_path(db: &Path) -> PathBuf {
    with_suffix(db, ".restore")
}

/// Where the database before a restore is kept.
pub fn before_restore_path(db: &Path) -> PathBuf {
    with_suffix(db, ".before-restore")
}

/// Checks `from` again and copies it to `staged_path(db)`, for
/// `finish_restore` at the next start.
pub fn stage_restore(from: &Path, db: &Path) -> Result<()> {
    let src = open_backup(from)?;
    let staged = staged_path(db);
    let _ = fs::remove_file(&staged);
    vacuum_into(&src, &staged).inspect_err(|_| {
        let _ = fs::remove_file(&staged);
    })
}

/// At start, before the database is opened: puts a staged restore in place.
/// Returns whether there was one. The old database (and its `-wal`) is kept
/// as `before_restore_path`, replacing an older one.
pub fn finish_restore(db: &Path) -> std::result::Result<bool, String> {
    let staged = staged_path(db);
    if !staged.exists() {
        return Ok(false);
    }
    let old = before_restore_path(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(with_suffix(&old, suffix));
    }
    let fail = |what: &Path, e: std::io::Error| format!("cannot move {}: {e}", what.display());
    if db.exists() {
        fs::rename(db, &old).map_err(|e| fail(db, e))?;
    }
    let wal = with_suffix(db, "-wal");
    if wal.exists() {
        // The log belongs to the old database: it goes along, as its own log.
        fs::rename(&wal, with_suffix(&old, "-wal")).map_err(|e| fail(&wal, e))?;
    }
    let _ = fs::remove_file(with_suffix(db, "-shm"));
    fs::rename(&staged, db).map_err(|e| fail(&staged, e))?;
    Ok(true)
}

/// The size on disk of the database and its log, in bytes.
pub fn size_on_disk(db: &Path) -> u64 {
    ["", "-wal"].iter().filter_map(|s| fs::metadata(with_suffix(db, s)).ok()).map(|m| m.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Hash, Kind, NewClip};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(name: &str) -> TempDir {
            let d = std::env::temp_dir().join(format!("clipjump-rs-upkeep-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            TempDir(d)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn add(s: &Store, text: &str, t: i64) {
        let mut hash = Hash::default();
        hash[0] = t as u8;
        let clip = NewClip {
            created_utc: t,
            kind: Kind::Text,
            size: 10,
            preview: text.into(),
            text: Some(text.into()),
            formats: Vec::new(),
            thumb: None,
            hash,
            source_exe: None,
            sensitive: false,
        };
        s.add_clip(0, &clip, None).unwrap();
    }

    #[test]
    fn backup_inspect_restore() {
        if !can_backup() {
            return; // an old winsqlite3: the menu says so instead
        }
        let t = TempDir::new("cycle");
        let db = t.0.join("clipjump-rs.db");
        let s = Store::open(&db).unwrap();
        add(&s, "one", 1);
        add(&s, "two", 2);
        s.compact().unwrap();
        let backup = t.0.join("backup.db");
        s.backup_to(&backup).unwrap();
        // A second backup to the same file is refused by SQLite.
        assert!(s.backup_to(&backup).is_err());
        assert_eq!(inspect(&backup).unwrap(), BackupInfo { channels: 1, clips: 2, history: 0 });

        add(&s, "three", 3);
        stage_restore(&backup, &db).unwrap();
        assert!(staged_path(&db).exists());
        drop(s);
        assert_eq!(finish_restore(&db), Ok(true));
        assert!(!staged_path(&db).exists());
        assert_eq!(finish_restore(&db), Ok(false));
        let s = Store::open(&db).unwrap();
        assert_eq!(s.list_channel(0).unwrap().len(), 2);
        drop(s);
        let old = Store::open_read_only(&before_restore_path(&db)).unwrap();
        assert_eq!(old.list_channel(0).unwrap().len(), 3);
        drop(old);
        assert!(size_on_disk(&db) > 0);
    }

    #[test]
    fn bad_backups_are_refused() {
        let t = TempDir::new("bad");
        let junk = t.0.join("junk.db");
        fs::write(&junk, b"not a database at all, just some text").unwrap();
        assert!(inspect(&junk).is_err());
        let other = t.0.join("other.db");
        Db::open(&other, Access::ReadWriteCreate).unwrap().exec("CREATE TABLE x(y)").unwrap();
        assert_eq!(inspect(&other).unwrap_err().to_string(), "it isn't a Clipjump Rust database");
        let newer = t.0.join("newer.db");
        drop(Store::open(&newer).unwrap());
        Db::open(&newer, Access::ReadWriteCreate).unwrap().exec("PRAGMA user_version = 99").unwrap();
        assert!(inspect(&newer).unwrap_err().to_string().contains("newer Clipjump Rust"));
        assert!(inspect(&t.0.join("missing.db")).is_err());
    }
}
