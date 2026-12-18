//! Clipjump Rust by droidgren: an unofficial Rust port of Clipjump, originally
//! made by Avi Aryan in AutoHotkey.
//! See PLAN.md for the design.

#![windows_subsystem = "windows"]

mod a11y;
mod about;
mod app;
mod appearance_dlg;
mod args;
mod capture;
mod caret;
mod channel_dlg;
mod clipboard;
mod cycle_dlg;
mod dlg;
mod edit;
mod explorer;
mod file_dlg;
mod foreground;
mod formats;
mod formats_dlg;
mod history_dlg;
mod hook;
mod hotkey;
mod ignore_dlg;
mod imaging;
mod instance;
mod launch;
mod limits_dlg;
mod list;
mod logger;
mod model;
mod organizer_dlg;
mod paste;
mod pastemode;
mod paths;
mod popup;
mod preview_dlg;
mod privacy_dlg;
mod remote;
mod res;
mod search;
mod search_box;
mod settings;
mod settings_dlg;
mod startup;
mod store;
mod strings;
mod tags_dlg;
mod theme;
mod tray;
mod update;
mod wide;
mod worker;

use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows::core::PCWSTR;

use crate::wide::to_wide;

fn main() {
    install_panic_hook();

    let args = match args::Args::parse(std::env::args_os().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            // A script's command for the running copy: no box to click away.
            if std::env::args_os().skip(1).any(|a| args::is_remote_option(&a.to_string_lossy())) {
                list::attach_console();
                eprint_line(&format!("{e}\n\n{}", strings::USAGE));
            } else {
                error_box(&format!("{e}\n\n{}", strings::USAGE));
            }
            std::process::exit(remote::BAD_ARGS);
        }
    };

    // --version: "Clipjump Rust 0.7.0 (abc1234)", to the console as --list.
    if args.version {
        list::attach_console();
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{} {} ({})", strings::APP_NAME, strings::VERSION, strings::COMMIT);
        std::process::exit(0);
    }

    // A command for the running copy: no message boxes, errors to stderr.
    if let Some(cmd) = args.remote {
        std::process::exit(run_remote(cmd));
    }

    // --exit (for the setup) only talks to the running copy.
    if args.exit {
        std::process::exit(instance::request_exit());
    }

    // --list reads the database next to a running instance; no mutex needed.
    if args.list {
        let code = match paths::resolve(args.data_dir.as_deref()) {
            Ok(p) => list::run(&p),
            Err(e) => {
                error_box(&e);
                1
            }
        };
        std::process::exit(code);
    }

    // The restart after a restore: the old copy is still ending.
    if let Some(pid) = args.after {
        instance::wait_for(pid);
    }

    // Before touching the disk: a second instance only notifies and exits.
    let instance = match instance::acquire() {
        instance::Acquire::First(guard) => guard,
        instance::Acquire::AlreadyRunning => {
            instance::notify_running();
            return;
        }
    };

    let paths = match paths::resolve(args.data_dir.as_deref()) {
        Ok(p) => p,
        Err(e) => {
            error_box(&e);
            std::process::exit(1);
        }
    };

    if args.debug
        && let Err(e) = logger::init(&paths.log_file())
    {
        error_box(&format!("Cannot open the log file {}:\n{e}", paths.log_file().display()));
    }
    dlog!(
        "{} {} starting (pid {}); {:?}, mode {:?}, root {}",
        strings::APP_NAME,
        strings::VERSION,
        std::process::id(),
        paths.install,
        paths.mode,
        paths.root.display()
    );

    let (store, note) = match open_store(&paths) {
        Ok(s) => s,
        Err(e) => {
            dlog!("fatal: {e}");
            error_box(&e);
            std::process::exit(1);
        }
    };

    let code = match app::run(paths, store, note) {
        Ok(c) => c,
        Err(e) => {
            dlog!("fatal: {e}");
            error_box(&format!("Clipjump Rust could not start:\n{e}"));
            1
        }
    };
    dlog!("exiting with code {code}");
    drop(instance);
    std::process::exit(code);
}

/// `--paste`, `--add`, `--channel`, `--clear`, `--clear-all`: sends the
/// command and returns the exit code (README, "Command line").
fn run_remote(cmd: remote::Command) -> i32 {
    list::attach_console();
    let cmd = match cmd {
        remote::Command::Add(None) => match read_stdin() {
            Ok(t) => remote::Command::Add(Some(t)),
            Err(e) => {
                eprint_line(&e);
                return remote::BAD_ARGS;
            }
        },
        c => c,
    };
    let (code, message) = remote::send(&cmd);
    if let Some(m) = message {
        eprint_line(&m);
    }
    code
}

/// `--add -`: the text on stdin, UTF-8 (a BOM dropped), at most 32 MB. NULs
/// can't be sent, so they are dropped.
fn read_stdin() -> Result<String, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(edit::MAX_TEXT_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot read the input: {e}"))?;
    if bytes.len() as u64 > edit::MAX_TEXT_FILE {
        return Err("The input is larger than 32 MB.".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "The input isn't UTF-8 text.".to_string())?;
    Ok(text.strip_prefix('\u{FEFF}').unwrap_or(&text).replace('\0', ""))
}

fn eprint_line(text: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// Opens the database, after putting a restored backup in place (Maintenance
/// > Restore). The second value is a note about that restore, for a toast.
fn open_store(paths: &paths::Paths) -> Result<(store::Store, Option<String>), String> {
    let db = paths.db_file();
    let fail = |e: &dyn std::fmt::Display| format!("Cannot open the clip database\n{}\n\n{e}", db.display());
    std::fs::create_dir_all(paths.data_dir()).map_err(|e| fail(&e))?;
    let note = match store::upkeep::finish_restore(&db) {
        Ok(false) => None,
        Ok(true) => {
            dlog!("restore: the backup is in place");
            Some(strings::RESTORED_NOTE.to_string())
        }
        Err(e) => {
            dlog!("restore: {e}");
            Some(strings::restore_not_finished(&e))
        }
    };
    let s = store::Store::open(&db).map_err(|e| fail(&e))?;
    dlog!("database {} (SQLite {})", db.display(), store::sqlite::version().unwrap_or_default());
    Ok((s, note))
}

/// Release builds use panic=abort, so without this a panic would vanish
/// silently. Log it (with --debug) and tell the user.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        dlog!("PANIC: {info}");
        error_box(&format!("Clipjump Rust stopped because of an internal error:\n\n{info}"));
    }));
}

fn error_box(text: &str) {
    let text = to_wide(text);
    let caption = to_wide(strings::ERR_TITLE);
    unsafe {
        MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(caption.as_ptr()), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
    }
}
