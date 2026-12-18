//! A thin SQLite layer (PLAN.md §6).
//!
//! The ~23 C functions we use sit in one table. By default it is filled from
//! Windows' own `winsqlite3.dll`, loaded at runtime from System32, so a missing
//! DLL or export gives a clear error instead of an exe that won't start. With
//! the `bundled-sqlite` feature the same table points at SQLite compiled in by
//! `libsqlite3-sys`.
//!
//! On x64 winsqlite3's `__stdcall` and the C convention are the same thing, so
//! the table uses `extern "C"` for both sources. The manifest targets amd64
//! only.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::path::Path;
use std::sync::OnceLock;

#[cfg(not(target_arch = "x86_64"))]
compile_error!("the SQLite function table assumes x86_64 (winsqlite3 uses __stdcall on x86)");

/// The feature floor fixed in M0 (PLAN.md §6): WAL, `user_version`,
/// `sqlite3_close_v2` and UPSERT are all older than this.
pub const MIN_VERSION_NUMBER: c_int = 3_024_000;
const MIN_VERSION_TEXT: &str = "3.24.0";

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;
const SQLITE_NULL: c_int = 5;
const OPEN_READONLY: c_int = 0x0000_0001;
const OPEN_READWRITE: c_int = 0x0000_0002;
const OPEN_CREATE: c_int = 0x0000_0004;
/// `SQLITE_TRANSIENT`: SQLite copies the bound value before the call returns.
const TRANSIENT: isize = -1;

#[repr(C)]
pub struct RawDb {
    _p: [u8; 0],
}
#[repr(C)]
pub struct RawStmt {
    _p: [u8; 0],
}

struct Api {
    libversion: unsafe extern "C" fn() -> *const c_char,
    libversion_number: unsafe extern "C" fn() -> c_int,
    open_v2: unsafe extern "C" fn(*const c_char, *mut *mut RawDb, c_int, *const c_char) -> c_int,
    close_v2: unsafe extern "C" fn(*mut RawDb) -> c_int,
    errmsg: unsafe extern "C" fn(*mut RawDb) -> *const c_char,
    errstr: unsafe extern "C" fn(c_int) -> *const c_char,
    extended_errcode: unsafe extern "C" fn(*mut RawDb) -> c_int,
    busy_timeout: unsafe extern "C" fn(*mut RawDb, c_int) -> c_int,
    /// The callback argument is a C function pointer; we always pass null.
    exec: unsafe extern "C" fn(*mut RawDb, *const c_char, *const c_void, *mut c_void, *mut *mut c_char) -> c_int,
    prepare_v2: unsafe extern "C" fn(*mut RawDb, *const c_char, c_int, *mut *mut RawStmt, *mut *const c_char) -> c_int,
    step: unsafe extern "C" fn(*mut RawStmt) -> c_int,
    reset: unsafe extern "C" fn(*mut RawStmt) -> c_int,
    finalize: unsafe extern "C" fn(*mut RawStmt) -> c_int,
    /// The destructor argument is a pointer-sized value; we pass `TRANSIENT`.
    bind_blob: unsafe extern "C" fn(*mut RawStmt, c_int, *const c_void, c_int, isize) -> c_int,
    bind_int64: unsafe extern "C" fn(*mut RawStmt, c_int, i64) -> c_int,
    bind_null: unsafe extern "C" fn(*mut RawStmt, c_int) -> c_int,
    bind_text: unsafe extern "C" fn(*mut RawStmt, c_int, *const c_char, c_int, isize) -> c_int,
    column_blob: unsafe extern "C" fn(*mut RawStmt, c_int) -> *const c_void,
    column_bytes: unsafe extern "C" fn(*mut RawStmt, c_int) -> c_int,
    column_int64: unsafe extern "C" fn(*mut RawStmt, c_int) -> i64,
    column_text: unsafe extern "C" fn(*mut RawStmt, c_int) -> *const u8,
    column_type: unsafe extern "C" fn(*mut RawStmt, c_int) -> c_int,
    last_insert_rowid: unsafe extern "C" fn(*mut RawDb) -> i64,
    changes: unsafe extern "C" fn(*mut RawDb) -> c_int,
}

/// Fills the table from `winsqlite3.dll` in System32 (never from the exe folder
/// or the current directory).
#[cfg(not(feature = "bundled-sqlite"))]
#[allow(clippy::missing_transmute_annotations)] // each target type is the field's type
fn load() -> std::result::Result<Api, String> {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows::core::{PCSTR, w};

    let lib = unsafe { LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(|e| format!("Windows' SQLite library (winsqlite3.dll) could not be loaded: {e}"))?;
    // The module stays loaded for the life of the process.
    macro_rules! f {
        ($name:literal) => {{
            let p = unsafe { GetProcAddress(lib, PCSTR(concat!($name, "\0").as_ptr())) }
                .ok_or_else(|| format!("winsqlite3.dll has no function {}", $name))?;
            // SAFETY: the export has the C signature of the field it fills.
            unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(p) }
        }};
    }
    Ok(Api {
        libversion: f!("sqlite3_libversion"),
        libversion_number: f!("sqlite3_libversion_number"),
        open_v2: f!("sqlite3_open_v2"),
        close_v2: f!("sqlite3_close_v2"),
        errmsg: f!("sqlite3_errmsg"),
        errstr: f!("sqlite3_errstr"),
        extended_errcode: f!("sqlite3_extended_errcode"),
        busy_timeout: f!("sqlite3_busy_timeout"),
        exec: f!("sqlite3_exec"),
        prepare_v2: f!("sqlite3_prepare_v2"),
        step: f!("sqlite3_step"),
        reset: f!("sqlite3_reset"),
        finalize: f!("sqlite3_finalize"),
        bind_blob: f!("sqlite3_bind_blob"),
        bind_int64: f!("sqlite3_bind_int64"),
        bind_null: f!("sqlite3_bind_null"),
        bind_text: f!("sqlite3_bind_text"),
        column_blob: f!("sqlite3_column_blob"),
        column_bytes: f!("sqlite3_column_bytes"),
        column_int64: f!("sqlite3_column_int64"),
        column_text: f!("sqlite3_column_text"),
        column_type: f!("sqlite3_column_type"),
        last_insert_rowid: f!("sqlite3_last_insert_rowid"),
        changes: f!("sqlite3_changes"),
    })
}

/// Fills the table from the SQLite that `libsqlite3-sys` compiles in.
#[cfg(feature = "bundled-sqlite")]
#[allow(clippy::missing_transmute_annotations)] // each target type is the field's type
fn load() -> std::result::Result<Api, String> {
    use libsqlite3_sys as s;
    // The bindings use their own opaque pointer types and an Option<fn> for
    // destructors; the ABI is identical, so only the Rust types differ.
    macro_rules! f {
        ($f:expr) => {
            unsafe { std::mem::transmute::<*const (), _>($f as *const ()) }
        };
    }
    Ok(Api {
        libversion: f!(s::sqlite3_libversion),
        libversion_number: f!(s::sqlite3_libversion_number),
        open_v2: f!(s::sqlite3_open_v2),
        // libsqlite3-sys 0.41 doesn't bind sqlite3_close_v2. Statements are
        // always finalized before a close, which makes the two equivalent.
        close_v2: f!(s::sqlite3_close),
        errmsg: f!(s::sqlite3_errmsg),
        errstr: f!(s::sqlite3_errstr),
        extended_errcode: f!(s::sqlite3_extended_errcode),
        busy_timeout: f!(s::sqlite3_busy_timeout),
        exec: f!(s::sqlite3_exec),
        prepare_v2: f!(s::sqlite3_prepare_v2),
        step: f!(s::sqlite3_step),
        reset: f!(s::sqlite3_reset),
        finalize: f!(s::sqlite3_finalize),
        bind_blob: f!(s::sqlite3_bind_blob),
        bind_int64: f!(s::sqlite3_bind_int64),
        bind_null: f!(s::sqlite3_bind_null),
        bind_text: f!(s::sqlite3_bind_text),
        column_blob: f!(s::sqlite3_column_blob),
        column_bytes: f!(s::sqlite3_column_bytes),
        column_int64: f!(s::sqlite3_column_int64),
        column_text: f!(s::sqlite3_column_text),
        column_type: f!(s::sqlite3_column_type),
        last_insert_rowid: f!(s::sqlite3_last_insert_rowid),
        changes: f!(s::sqlite3_changes),
    })
}

/// The loaded and version-checked table. Loaded once per process.
fn api() -> Result<&'static Api> {
    static API: OnceLock<std::result::Result<Api, String>> = OnceLock::new();
    let r = API.get_or_init(|| {
        let api = load()?;
        let n = unsafe { (api.libversion_number)() };
        if n < MIN_VERSION_NUMBER {
            let v = unsafe { cstr((api.libversion)()) };
            return Err(format!(
                "Windows' SQLite (winsqlite3.dll) is version {v}; Clipjump Rust needs {MIN_VERSION_TEXT} or later."
            ));
        }
        Ok(api)
    });
    r.as_ref().map_err(|e| Error::other(e.clone()))
}

/// The SQLite version number in use, such as 3053004.
pub fn version_number() -> Result<c_int> {
    let api = api()?;
    Ok(unsafe { (api.libversion_number)() })
}

/// The SQLite version in use, such as "3.53.4".
pub fn version() -> Result<String> {
    let api = api()?;
    Ok(unsafe { cstr((api.libversion)()) })
}

unsafe fn cstr(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The extended SQLite result code, or `None` for errors raised here.
    pub code: Option<i32>,
    pub msg: String,
}

impl Error {
    pub fn other(msg: impl Into<String>) -> Error {
        Error { code: None, msg: msg.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code {
            Some(c) => write!(f, "{} (SQLite error {c})", self.msg),
            None => f.write_str(&self.msg),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Read and write; create the file if it is missing.
    ReadWriteCreate,
    /// Read only; the file must exist.
    ReadOnly,
}

/// One connection. It may move between threads but is used by one at a time.
pub struct Db {
    raw: *mut RawDb,
    api: &'static Api,
}

// SAFETY: SQLite connections may be used from any thread as long as only one
// thread uses a connection at a time, which `&mut`/ownership guarantees here
// (no `Sync`).
unsafe impl Send for Db {}

impl Db {
    pub fn open(path: &Path, access: Access) -> Result<Db> {
        let api = api()?;
        let utf8 = path.to_str().ok_or_else(|| Error::other(format!("{} is not a valid path", path.display())))?;
        let c = CString::new(utf8).map_err(|_| Error::other("path contains a NUL character"))?;
        let flags = match access {
            Access::ReadWriteCreate => OPEN_READWRITE | OPEN_CREATE,
            Access::ReadOnly => OPEN_READONLY,
        };
        let mut raw = std::ptr::null_mut();
        let rc = unsafe { (api.open_v2)(c.as_ptr(), &mut raw, flags, std::ptr::null()) };
        let db = Db { raw, api };
        if rc != SQLITE_OK {
            let e = if raw.is_null() { Error { code: Some(rc), msg: errstr(api, rc) } } else { db.error(rc) };
            return Err(e); // Drop closes the handle.
        }
        unsafe { (api.busy_timeout)(raw, 5000) };
        Ok(db)
    }

    fn error(&self, rc: c_int) -> Error {
        let code = unsafe { (self.api.extended_errcode)(self.raw) };
        let msg = unsafe { cstr((self.api.errmsg)(self.raw)) };
        Error { code: Some(if code != 0 { code } else { rc }), msg }
    }

    fn check(&self, rc: c_int) -> Result<()> {
        if rc == SQLITE_OK { Ok(()) } else { Err(self.error(rc)) }
    }

    /// Runs one or more statements that return no rows we need.
    pub fn exec(&self, sql: &str) -> Result<()> {
        let c = CString::new(sql).map_err(|_| Error::other("SQL contains a NUL character"))?;
        let rc = unsafe {
            (self.api.exec)(self.raw, c.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut())
        };
        self.check(rc)
    }

    pub fn prepare(&self, sql: &str) -> Result<Stmt<'_>> {
        let len = c_int::try_from(sql.len()).map_err(|_| Error::other("SQL too long"))?;
        let mut raw = std::ptr::null_mut();
        let rc = unsafe { (self.api.prepare_v2)(self.raw, sql.as_ptr().cast(), len, &mut raw, std::ptr::null_mut()) };
        self.check(rc)?;
        if raw.is_null() {
            return Err(Error::other("empty SQL statement"));
        }
        Ok(Stmt { raw, db: self })
    }

    /// Runs `f` inside `BEGIN IMMEDIATE` … `COMMIT`, rolling back on error.
    pub fn transaction<T>(&self, f: impl FnOnce(&Db) -> Result<T>) -> Result<T> {
        self.exec("BEGIN IMMEDIATE")?;
        match f(self) {
            Ok(v) => match self.exec("COMMIT") {
                Ok(()) => Ok(v),
                Err(e) => {
                    let _ = self.exec("ROLLBACK");
                    Err(e)
                }
            },
            Err(e) => {
                let _ = self.exec("ROLLBACK");
                Err(e)
            }
        }
    }

    /// One integer from a query that returns a single row, such as a PRAGMA.
    pub fn query_i64(&self, sql: &str) -> Result<i64> {
        let mut s = self.prepare(sql)?;
        if s.step()? { Ok(s.col_i64(0)) } else { Err(Error::other(format!("no row from: {sql}"))) }
    }

    pub fn last_insert_rowid(&self) -> i64 {
        unsafe { (self.api.last_insert_rowid)(self.raw) }
    }

    /// Rows changed by the last INSERT, UPDATE or DELETE.
    pub fn changes(&self) -> i64 {
        unsafe { (self.api.changes)(self.raw) as i64 }
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // Every Stmt borrows the Db, so all are finalized by now.
            unsafe { (self.api.close_v2)(self.raw) };
        }
    }
}

fn errstr(api: &Api, rc: c_int) -> String {
    unsafe { cstr((api.errstr)(rc)) }
}

/// A prepared statement. Parameter and column indexes follow SQLite: binds
/// count from 1, columns from 0.
pub struct Stmt<'a> {
    raw: *mut RawStmt,
    db: &'a Db,
}

impl Stmt<'_> {
    fn api(&self) -> &'static Api {
        self.db.api
    }

    pub fn bind_i64(&mut self, i: i32, v: i64) -> Result<()> {
        let rc = unsafe { (self.api().bind_int64)(self.raw, i, v) };
        self.db.check(rc)
    }

    pub fn bind_text(&mut self, i: i32, v: &str) -> Result<()> {
        let len = c_int::try_from(v.len()).map_err(|_| Error::other("text too long for SQLite"))?;
        let rc = unsafe { (self.api().bind_text)(self.raw, i, v.as_ptr().cast(), len, TRANSIENT) };
        self.db.check(rc)
    }

    pub fn bind_opt_text(&mut self, i: i32, v: Option<&str>) -> Result<()> {
        match v {
            Some(s) => self.bind_text(i, s),
            None => self.bind_null(i),
        }
    }

    pub fn bind_blob(&mut self, i: i32, v: &[u8]) -> Result<()> {
        let len = c_int::try_from(v.len()).map_err(|_| Error::other("data too large for SQLite"))?;
        let rc = unsafe { (self.api().bind_blob)(self.raw, i, v.as_ptr().cast(), len, TRANSIENT) };
        self.db.check(rc)
    }

    pub fn bind_null(&mut self, i: i32) -> Result<()> {
        let rc = unsafe { (self.api().bind_null)(self.raw, i) };
        self.db.check(rc)
    }

    /// Advances: `Ok(true)` when a row is ready, `Ok(false)` when done.
    pub fn step(&mut self) -> Result<bool> {
        match unsafe { (self.api().step)(self.raw) } {
            SQLITE_ROW => Ok(true),
            SQLITE_DONE => Ok(false),
            rc => Err(self.db.error(rc)),
        }
    }

    /// Runs a statement that returns no rows.
    pub fn run(&mut self) -> Result<()> {
        while self.step()? {}
        Ok(())
    }

    /// Makes the statement ready to run again; bindings are kept.
    pub fn reset(&mut self) {
        unsafe { (self.api().reset)(self.raw) };
    }

    pub fn col_is_null(&self, i: i32) -> bool {
        unsafe { (self.api().column_type)(self.raw, i) == SQLITE_NULL }
    }

    pub fn col_i64(&self, i: i32) -> i64 {
        unsafe { (self.api().column_int64)(self.raw, i) }
    }

    /// The text, or `None` for NULL. Invalid UTF-8 is replaced.
    pub fn col_text(&self, i: i32) -> Option<String> {
        if self.col_is_null(i) {
            return None;
        }
        unsafe {
            let p = (self.api().column_text)(self.raw, i);
            let n = (self.api().column_bytes)(self.raw, i).max(0) as usize;
            if p.is_null() {
                return Some(String::new());
            }
            Some(String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned())
        }
    }

    pub fn col_blob(&self, i: i32) -> Vec<u8> {
        unsafe {
            let p = (self.api().column_blob)(self.raw, i);
            let n = (self.api().column_bytes)(self.raw, i).max(0) as usize;
            if p.is_null() || n == 0 { Vec::new() } else { std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec() }
        }
    }
}

impl Drop for Stmt<'_> {
    fn drop(&mut self) {
        unsafe { (self.api().finalize)(self.raw) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> (std::path::PathBuf, Db) {
        let dir = std::env::temp_dir().join(format!("clipjump-rs-sqlite-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db"), Access::ReadWriteCreate).unwrap();
        (dir, db)
    }

    #[test]
    fn version_meets_minimum() {
        let v = version().unwrap();
        assert!(v.starts_with("3."), "{v}");
    }

    #[test]
    fn bind_and_read_back() {
        let (dir, db) = temp_db("bind");
        db.exec("CREATE TABLE t(i INTEGER, s TEXT, b BLOB)").unwrap();
        {
            let mut s = db.prepare("INSERT INTO t VALUES(?1, ?2, ?3)").unwrap();
            s.bind_i64(1, -7).unwrap();
            s.bind_text(2, "h\u{e9}llo \u{1F600}").unwrap();
            s.bind_blob(3, &[0, 1, 2, 255]).unwrap();
            s.run().unwrap();
            s.reset();
            s.bind_i64(1, i64::MAX).unwrap();
            s.bind_opt_text(2, None).unwrap();
            s.bind_blob(3, &[]).unwrap();
            s.run().unwrap();
        }
        assert_eq!(db.last_insert_rowid(), 2);
        let mut s = db.prepare("SELECT i, s, b FROM t ORDER BY rowid").unwrap();
        assert!(s.step().unwrap());
        assert_eq!(
            (s.col_i64(0), s.col_text(1).as_deref(), s.col_blob(2)),
            (-7, Some("h\u{e9}llo \u{1F600}"), vec![0, 1, 2, 255])
        );
        assert!(s.step().unwrap());
        assert_eq!((s.col_i64(0), s.col_text(1), s.col_blob(2)), (i64::MAX, None, vec![]));
        assert!(!s.step().unwrap());
        drop(s);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn errors_carry_message_and_code() {
        let (dir, db) = temp_db("err");
        let e = db.exec("SELECT * FROM missing").unwrap_err();
        assert!(e.msg.contains("missing"), "{e}");
        assert_eq!(e.code, Some(1));
        assert!(db.prepare("NOT SQL").is_err());
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn transaction_rolls_back_on_error() {
        let (dir, db) = temp_db("tx");
        db.exec("CREATE TABLE t(i INTEGER)").unwrap();
        let r: Result<()> = db.transaction(|db| {
            db.exec("INSERT INTO t VALUES(1)")?;
            Err(Error::other("boom"))
        });
        assert!(r.is_err());
        assert_eq!(db.query_i64("SELECT count(*) FROM t").unwrap(), 0);
        db.transaction(|db| db.exec("INSERT INTO t VALUES(1)")).unwrap();
        assert_eq!(db.query_i64("SELECT count(*) FROM t").unwrap(), 1);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn read_only_open_of_missing_file_fails() {
        let p = std::env::temp_dir().join(format!("clipjump-rs-missing-{}.db", std::process::id()));
        assert!(Db::open(&p, Access::ReadOnly).is_err());
        assert!(!p.exists());
    }
}
