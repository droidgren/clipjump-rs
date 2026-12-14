//! The hidden app window and its message loop. All app state lives on this
//! (the UI) thread.
//!
//! The window is a hidden top-level `WS_POPUP`, not message-only: message-only
//! windows don't receive the TaskbarCreated broadcast.
//!
//! State is in a thread-local `RefCell`. Menus and dialogs run modal loops that
//! call back into `wndproc`, so a borrow is never held across one of them.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    KillTimer, MSG, MSGFLT_ALLOW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetTimer,
    TranslateMessage, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_TIMER, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{Error, PCWSTR, w};

use crate::paths::Paths;
use crate::tray::{Command, Tray};
use crate::{about, dlog};

pub const CLASS_NAME: PCWSTR = w!("clipjump-rs.main");
pub const WM_APP_TRAY: u32 = WM_APP + 1;
/// Posted by a second instance before it exits.
pub const WM_APP_ANOTHER_INSTANCE: u32 = WM_APP + 2;

/// `NIN_SELECT | NINF_KEY`: Enter or Space on the focused tray icon.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

const TIMER_TRAY_RETRY: usize = 1;
const TRAY_RETRY_MS: u32 = 1000;
/// About two minutes; TaskbarCreated covers anything later.
const TRAY_RETRY_MAX: u32 = 120;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

struct App {
    hinst: HINSTANCE,
    paths: Paths,
    tray: Tray,
    tray_retries: u32,
    about_open: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app state if it exists and isn't already borrowed further
/// up the stack (re-entry from a modal loop).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| match cell.try_borrow_mut() {
        Ok(mut guard) => guard.as_mut().map(f),
        Err(_) => {
            dlog!("app state re-entered; message skipped");
            None
        }
    })
}

/// Creates the window and tray icon and runs the message loop until Exit.
pub fn run(paths: Paths) -> windows::core::Result<i32> {
    unsafe {
        let hinst = HINSTANCE(GetModuleHandleW(PCWSTR::null())?.0);

        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        TASKBAR_CREATED.store(taskbar_created, Ordering::Relaxed);

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("Clipjump Rust"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        )?;

        // Let these through even if a less-privileged process sends them
        // (Explorer or a second instance at a lower integrity level).
        for m in [taskbar_created, WM_APP_ANOTHER_INSTANCE] {
            if m != 0 {
                let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
            }
        }

        let mut tray = Tray::new(hwnd, hinst);
        if !tray.add() {
            SetTimer(Some(hwnd), TIMER_TRAY_RETRY, TRAY_RETRY_MS, None);
        }
        APP.with(|cell| *cell.borrow_mut() = Some(App { hinst, paths, tray, tray_retries: 0, about_open: false }));
        dlog!("window created; entering message loop");

        let mut msg = MSG::default();
        loop {
            let r = GetMessageW(&mut msg, None, 0, 0).0;
            if r == 0 {
                break;
            }
            if r == -1 {
                let e = Error::from_thread();
                APP.with(|cell| cell.borrow_mut().take());
                return Err(e);
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Dropping the app removes the tray icon.
        APP.with(|cell| cell.borrow_mut().take());
        Ok(msg.wParam.0 as i32)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_TRAY => {
            on_tray(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_APP_ANOTHER_INSTANCE => {
            dlog!("another instance was started");
            with_app(|a| a.tray.ensure());
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_TRAY_RETRY => {
            let done = with_app(|a| {
                a.tray_retries += 1;
                a.tray.add() || a.tray_retries >= TRAY_RETRY_MAX
            })
            .unwrap_or(false);
            if done {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_TRAY_RETRY);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            with_app(|a| a.tray.remove());
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            dlog!("TaskbarCreated: re-adding the tray icon");
            if with_app(|a| a.tray.readd()).unwrap_or(false) {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_TRAY_RETRY);
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Tray callback, `NOTIFYICON_VERSION_4` layout: the event is in LOWORD(lParam),
/// the anchor point in wParam.
fn on_tray(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let event = (lparam.0 as u32) & 0xFFFF;
    let pt = POINT { x: (wparam.0 & 0xFFFF) as u16 as i16 as i32, y: ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32 };
    match event {
        WM_CONTEXTMENU => {
            if let Some(cmd) = Tray::show_menu(hwnd, pt) {
                run_command(hwnd, cmd);
            }
        }
        WM_LBUTTONDBLCLK | NIN_KEYSELECT => run_command(hwnd, Command::About),
        _ => {}
    }
}

fn run_command(hwnd: HWND, cmd: Command) {
    dlog!("command {cmd:?}");
    match cmd {
        Command::About => {
            let ctx = with_app(|a| {
                if a.about_open {
                    None
                } else {
                    a.about_open = true;
                    Some((a.hinst, a.paths.clone()))
                }
            })
            .flatten();
            if let Some((hinst, paths)) = ctx {
                about::show(hinst, &paths);
                with_app(|a| a.about_open = false);
            }
        }
        Command::Exit => unsafe {
            let _ = DestroyWindow(hwnd);
        },
    }
}
