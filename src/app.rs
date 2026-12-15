//! The hidden app window and its message loop. All app state lives on this
//! (the UI) thread.
//!
//! The window is a hidden top-level `WS_POPUP`, not message-only: message-only
//! windows don't receive the TaskbarCreated broadcast.
//!
//! State is in a thread-local `RefCell`. Menus and dialogs run modal loops that
//! call back into `wndproc`, so a borrow is never held across one of them.
//!
//! Capture (PLAN.md §4): `WM_CLIPBOARDUPDATE` (re)starts a short timer, so a
//! burst of changes is read once, in its final state. The worker thread reads
//! and stores the clip and reports back with `WM_APP_WORKER`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetMessageW, KillTimer, MSG, MSGFLT_ALLOW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetTimer,
    TranslateMessage, WM_APP, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_TIMER,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{Error, PCWSTR, w};

use crate::model::{ClipMeta, DEFAULT_CHANNEL};
use crate::paths::Paths;
use crate::popup::Popup;
use crate::store::Store;
use crate::tray::{Command, Tray};
use crate::worker::{Event, Worker};
use crate::{about, dlog, strings};

pub const CLASS_NAME: PCWSTR = w!("clipjump-rs.main");
pub const WM_APP_TRAY: u32 = WM_APP + 1;
/// Posted by a second instance before it exits.
pub const WM_APP_ANOTHER_INSTANCE: u32 = WM_APP + 2;
/// Posted by the worker when it has events.
const WM_APP_WORKER: u32 = WM_APP + 3;

/// `NIN_SELECT | NINF_KEY`: Enter or Space on the focused tray icon.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

const TIMER_TRAY_RETRY: usize = 1;
const TRAY_RETRY_MS: u32 = 1000;
/// About two minutes; TaskbarCreated covers anything later.
const TRAY_RETRY_MAX: u32 = 120;
const TIMER_CAPTURE: usize = 2;
/// Debounce for clipboard changes (PLAN.md §4).
const CAPTURE_DELAY_MS: u32 = 60;
const TIMER_TOAST: usize = 3;
const TOAST_MS: u32 = 600;
const ERROR_TOAST_MS: u32 = 4000;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

struct App {
    hinst: HINSTANCE,
    paths: Paths,
    tray: Tray,
    tray_retries: u32,
    about_open: bool,
    channel_name: String,
    /// Channel 0, newest first.
    clips: Vec<ClipMeta>,
    toast: Option<Popup>,
    listening: bool,
    // Last: dropping it waits briefly for the thread to stop.
    worker: Worker,
}

impl App {
    fn update_tip(&mut self) {
        self.tray.set_tip(strings::tray_tip(&self.channel_name, self.clips.len()));
    }

    fn show_toast(&mut self, hwnd: HWND, text: &str, ms: u32) {
        let Some(toast) = self.toast.as_mut() else { return };
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        toast.show_text(text, pt);
        unsafe { SetTimer(Some(hwnd), TIMER_TOAST, ms, None) };
    }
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

/// Creates the window and tray icon, starts capturing into `store`, and runs
/// the message loop until Exit.
pub fn run(paths: Paths, store: Store) -> Result<i32, String> {
    let channel_name = store.channel_name(DEFAULT_CHANNEL).unwrap_or_else(|_| "Default".into());
    let clips = store.list_channel(DEFAULT_CHANNEL).map_err(|e| format!("cannot read the clips: {e}"))?;
    dlog!("{} clips in {{{channel_name}}}", clips.len());
    unsafe {
        let hinst = HINSTANCE(GetModuleHandleW(PCWSTR::null()).map_err(|e| e.to_string())?.0);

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
            return Err(format!("cannot register the window class: {}", Error::from_thread()));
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
        )
        .map_err(|e| format!("cannot create the main window: {e}"))?;

        // Let these through even if a less-privileged process sends them
        // (Explorer or a second instance at a lower integrity level).
        for m in [taskbar_created, WM_APP_ANOTHER_INSTANCE] {
            if m != 0 {
                let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
            }
        }

        let worker = match Worker::start(store, hwnd, WM_APP_WORKER) {
            Ok(w) => w,
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(format!("cannot start the worker thread: {e}"));
            }
        };
        let toast = Popup::new(hinst).inspect_err(|e| dlog!("popup window: {e}")).ok();

        let mut tray = Tray::new(hwnd, hinst);
        tray.set_tip(strings::tray_tip(&channel_name, clips.len()));
        if !tray.add() {
            SetTimer(Some(hwnd), TIMER_TRAY_RETRY, TRAY_RETRY_MS, None);
        }

        let listening = match AddClipboardFormatListener(hwnd) {
            Ok(()) => true,
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(format!("cannot watch the clipboard: {e}"));
            }
        };

        APP.with(|cell| {
            *cell.borrow_mut() = Some(App {
                hinst,
                paths,
                tray,
                tray_retries: 0,
                about_open: false,
                channel_name,
                clips,
                toast,
                listening,
                worker,
            })
        });
        dlog!("window created; watching the clipboard; entering message loop");

        let mut msg = MSG::default();
        loop {
            let r = GetMessageW(&mut msg, None, 0, 0).0;
            if r == 0 {
                break;
            }
            if r == -1 {
                let e = Error::from_thread();
                APP.with(|cell| cell.borrow_mut().take());
                return Err(format!("message loop failed: {e}"));
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Dropping the app removes the tray icon and stops the worker.
        APP.with(|cell| cell.borrow_mut().take());
        Ok(msg.wParam.0 as i32)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            // Restarting the timer collapses a burst of changes into one read.
            unsafe { SetTimer(Some(hwnd), TIMER_CAPTURE, CAPTURE_DELAY_MS, None) };
            LRESULT(0)
        }
        WM_APP_WORKER => {
            on_worker(hwnd);
            LRESULT(0)
        }
        WM_APP_TRAY => {
            on_tray(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_APP_ANOTHER_INSTANCE => {
            dlog!("another instance was started");
            with_app(|a| a.tray.ensure());
            LRESULT(0)
        }
        WM_TIMER => {
            on_timer(hwnd, wparam.0);
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            with_app(|a| {
                if a.listening {
                    unsafe {
                        let _ = RemoveClipboardFormatListener(hwnd);
                    }
                    a.listening = false;
                }
                if let Some(t) = &a.toast {
                    t.hide();
                }
                a.tray.remove();
            });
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

fn on_timer(hwnd: HWND, id: usize) {
    match id {
        TIMER_CAPTURE => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_CAPTURE);
            }
            with_app(|a| a.worker.capture());
        }
        TIMER_TOAST => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_TOAST);
            }
            with_app(|a| {
                if let Some(t) = &a.toast {
                    t.hide();
                }
            });
        }
        TIMER_TRAY_RETRY => {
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
        }
        _ => {}
    }
}

/// Drains the worker's events.
fn on_worker(hwnd: HWND) {
    with_app(|a| {
        while let Some(event) = a.worker.try_event() {
            match event {
                Event::Added(meta) => {
                    a.clips.insert(0, meta);
                    a.update_tip();
                    let text = strings::copied_toast(&a.channel_name);
                    a.show_toast(hwnd, &text, TOAST_MS);
                }
                Event::Failed(e) => a.show_toast(hwnd, &strings::save_failed_toast(&e), ERROR_TOAST_MS),
            }
        }
    });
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
