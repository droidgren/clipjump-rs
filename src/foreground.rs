//! Watches the foreground window, so the hook can leave Ctrl+V alone where
//! our paste can't arrive (PLAN.md §7).
//!
//! Windows blocks `SendInput` into a window of a more privileged (elevated)
//! process when we aren't elevated (UIPI). If paste mode opened there, the
//! final Ctrl+V would be lost. So whenever the foreground window changes, its
//! process is checked here and the hook is told to pass Ctrl+V through.
//! Windows on the ignore list (`ignore_apps`, `ignore_classes`) get a normal
//! Ctrl+V the same way, as in the original.
//!
//! The installed variant (the `uiaccess` feature, PLAN.md §3 v0.6) runs with
//! UI access, which UIPI lets through: its hook sees the keys typed into
//! elevated windows and its `SendInput` reaches them, so paste mode works
//! there and nothing passes through for being elevated. The same goes when
//! the app itself runs as administrator.
//!
//! It also remembers the last window of another program that was in front
//! (not the taskbar), which is where the History window pastes.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TokenElevation, TokenUIAccess,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EVENT_SYSTEM_FOREGROUND, GW_OWNER, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsWindow, SetForegroundWindow, WINEVENT_OUTOFCONTEXT,
};

use crate::{dlog, hook};

/// True if our keys reach elevated windows: we run as administrator or with
/// UI access.
static WE_REACH_ELEVATED: AtomicBool = AtomicBool::new(false);
static LAST_PASSTHROUGH: AtomicBool = AtomicBool::new(false);
/// The last foreground window of another program, or 0.
static LAST_OTHER: AtomicIsize = AtomicIsize::new(0);
/// The ignore list: exe names and window classes.
static IGNORED: Mutex<(Vec<String>, Vec<String>)> = Mutex::new((Vec::new(), Vec::new()));

/// Shell windows that get the foreground for a moment on the way to our
/// windows (the tray menu): never the window to paste into.
const SHELL_CLASSES: [&str; 5] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Windows.UI.Core.CoreWindow",
];

/// Keeps the WinEvent hook; it is removed when dropped. Callbacks arrive
/// through the message loop of the thread that created it.
pub struct Watch(HWINEVENTHOOK);

impl Watch {
    pub fn start() -> Watch {
        let elevated = we_are_elevated();
        let ui = ui_access();
        dlog!("running as administrator: {elevated}; UI access: {ui}");
        WE_REACH_ELEVATED.store(elevated || ui, Ordering::Relaxed);
        let h = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if h.is_invalid() {
            dlog!("SetWinEventHook failed; Ctrl+V in elevated windows may not paste");
        }
        update(unsafe { GetForegroundWindow() });
        Watch(h)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = UnhookWinEvent(self.0);
            }
        }
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    update(hwnd);
}

fn update(hwnd: HWND) {
    remember(hwnd);
    let elevated = !WE_REACH_ELEVATED.load(Ordering::Relaxed) && window_elevated(hwnd);
    let ignored = !elevated && is_ignored(hwnd);
    let pass = elevated || ignored;
    hook::set_passthrough(pass);
    if LAST_PASSTHROUGH.swap(pass, Ordering::Relaxed) != pass {
        let why = if elevated {
            "is elevated"
        } else if ignored {
            "is on the ignore list"
        } else {
            "is neither elevated nor ignored"
        };
        dlog!("foreground window {why}: Ctrl+V {}", if pass { "passes through" } else { "opens paste mode" });
    }
}

/// New ignore lists (settings); applies them to the window in front now.
pub fn set_ignored(apps: &[String], classes: &[String]) {
    if let Ok(mut g) = IGNORED.lock() {
        *g = (apps.to_vec(), classes.to_vec());
    }
    update(unsafe { GetForegroundWindow() });
}

/// True if `hwnd`'s program or window class is on the ignore list.
fn is_ignored(hwnd: HWND) -> bool {
    let Ok(g) = IGNORED.lock() else { return false };
    let (apps, classes) = &*g;
    if hwnd.is_invalid() || (apps.is_empty() && classes.is_empty()) {
        return false;
    }
    let (exe, class) = window_program(hwnd);
    exe.is_some_and(|e| apps.iter().any(|a| a.eq_ignore_ascii_case(&e)))
        || class.is_some_and(|c| classes.iter().any(|k| k.eq_ignore_ascii_case(&c)))
}

/// The exe file name of `hwnd`'s program and its window class.
pub fn window_program(hwnd: HWND) -> (Option<String>, Option<String>) {
    if hwnd.is_invalid() {
        return (None, None);
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let exe = if pid == 0 { None } else { crate::clipboard::process_exe_name(pid) };
    (exe, class_name(hwnd))
}

/// A window's class name.
pub fn class_name(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

/// A window's title, or None if it has none. For another program's window
/// this reads the title Windows keeps and sends it no message, so a hung
/// program can't block us.
pub fn window_title(hwnd: HWND) -> Option<String> {
    if hwnd.is_invalid() {
        return None;
    }
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) }.max(0) as usize;
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

/// True if `hwnd` has an owner window, as dialogs and popups do.
pub fn has_owner(hwnd: HWND) -> bool {
    !hwnd.is_invalid() && unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|o| !o.is_invalid())
}

/// True for the taskbar and the windows that come with it.
pub fn is_shell_window(hwnd: HWND) -> bool {
    class_name(hwnd).is_some_and(|c| SHELL_CLASSES.contains(&c.as_str()))
}

fn remember(hwnd: HWND) {
    if hwnd.is_invalid() {
        return;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 || pid == std::process::id() {
        return;
    }
    if !is_shell_window(hwnd) {
        LAST_OTHER.store(hwnd.0 as isize, Ordering::Relaxed);
    }
}

/// The last window of another program that was in front, if it still exists.
pub fn last_other() -> Option<HWND> {
    let h = HWND(LAST_OTHER.load(Ordering::Relaxed) as *mut _);
    (!h.is_invalid() && unsafe { IsWindow(Some(h)) }.as_bool()).then_some(h)
}

/// Brings one of our windows (a dialog opened from paste mode) to the front.
/// Windows lets only the foreground program do that, and paste mode runs
/// while another program is in front: attaching to its input thread for a
/// moment makes us count as it.
pub fn bring_to_front(hwnd: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        let fg_thread = if fg.is_invalid() { 0 } else { GetWindowThreadProcessId(fg, None) };
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = SetForegroundWindow(hwnd);
        let _ = BringWindowToTop(hwnd);
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
    }
}

/// Gives the foreground back to `hwnd` (the program a dialog of ours was
/// opened over) and waits a little for it to arrive, so keys sent next go
/// there.
pub fn give_back(hwnd: HWND) {
    unsafe {
        if hwnd.is_invalid() || !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let _ = SetForegroundWindow(hwnd);
        for _ in 0..30 {
            if GetForegroundWindow() == hwnd {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        dlog!("the window pasted into did not come back to the front");
    }
}

/// True if the window's process is elevated, or so protected that we can't
/// even ask (then our paste couldn't reach it either).
fn window_elevated(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return false;
    }
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { return true };
    let r = token_flag(process, TokenElevation).unwrap_or(true);
    unsafe {
        let _ = CloseHandle(process);
    }
    r
}

/// True if this process runs as administrator.
pub fn we_are_elevated() -> bool {
    token_flag(unsafe { GetCurrentProcess() }, TokenElevation).unwrap_or(false)
}

/// True if this process runs with UI access: the installed variant, started
/// from Program Files with its signature accepted. Windows doesn't start an
/// exe that asks for UI access and fails those checks, so with the
/// `uiaccess` feature this is normally true.
pub fn ui_access() -> bool {
    static UI_ACCESS: OnceLock<bool> = OnceLock::new();
    *UI_ACCESS.get_or_init(|| token_flag(unsafe { GetCurrentProcess() }, TokenUIAccess).unwrap_or(false))
}

/// A yes/no fact about a process's token: `TokenElevation` or
/// `TokenUIAccess`, which both answer with one DWORD. None if the token
/// can't be read.
fn token_flag(process: HANDLE, class: TOKEN_INFORMATION_CLASS) -> Option<bool> {
    const _: () = assert!(size_of::<TOKEN_ELEVATION>() == size_of::<u32>());
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut value = 0u32;
        let mut len = 0;
        let r = GetTokenInformation(
            token,
            class,
            Some(&mut value as *mut u32 as *mut _),
            size_of::<u32>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        r.ok()?;
        Some(value != 0)
    }
}
