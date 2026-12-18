//! Clipjump Rust by droidgren: an unofficial Rust port of Clipjump, originally
//! made by Avi Aryan in AutoHotkey.
//! See PLAN.md for the design.

#![windows_subsystem = "windows"]

mod about;
mod app;
mod args;
mod capture;
mod caret;
mod channel_dlg;
mod clipboard;
mod cycle_dlg;
mod dlg;
mod edit;
mod explorer;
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
mod res;
mod search;
mod search_box;
mod settings;
mod settings_dlg;
mod startup;
mod store;
mod strings;
mod tags_dlg;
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
            error_box(&format!("{e}\n\n{}", strings::USAGE));
            std::process::exit(2);
        }
    };

    // --version: "Clipjump Rust 0.7.0 (abc1234)", to the console as --list.
    if args.version {
        list::attach_console();
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{} {} ({})", strings::APP_NAME, strings::VERSION, strings::COMMIT);
        std::process::exit(0);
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

    let store = match open_store(&paths) {
        Ok(s) => s,
        Err(e) => {
            dlog!("fatal: {e}");
            error_box(&e);
            std::process::exit(1);
        }
    };

    let code = match app::run(paths, store) {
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

fn open_store(paths: &paths::Paths) -> Result<store::Store, String> {
    let db = paths.db_file();
    let fail = |e: &dyn std::fmt::Display| format!("Cannot open the clip database\n{}\n\n{e}", db.display());
    std::fs::create_dir_all(paths.data_dir()).map_err(|e| fail(&e))?;
    let s = store::Store::open(&db).map_err(|e| fail(&e))?;
    dlog!("database {} (SQLite {})", db.display(), store::sqlite::version().unwrap_or_default());
    Ok(s)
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
