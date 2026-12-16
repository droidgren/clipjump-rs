//! Watches the foreground window, so the hook can leave Ctrl+V alone where
//! our paste can't arrive (PLAN.md §7).
//!
//! Windows blocks `SendInput` into a window of a more privileged (elevated)
//! process when we aren't elevated (UIPI). If paste mode opened there, the
//! final Ctrl+V would be lost. So whenever the foreground window changes, its
//! process is checked here and the hook is told to pass Ctrl+V through.
//! Ignoring Ctrl+V in chosen windows (M8) will hook in here as well.
//!
//! It also remembers the last window of another program that was in front
//! (not the taskbar), which is where the History window pastes.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IsWindow,
    SetForegroundWindow, WINEVENT_OUTOFCONTEXT,
};

use crate::{dlog, hook};

static WE_ARE_ELEVATED: AtomicBool = AtomicBool::new(false);
static LAST_PASSTHROUGH: AtomicBool = AtomicBool::new(false);
/// The last foreground window of another program, or 0.
static LAST_OTHER: AtomicIsize = AtomicIsize::new(0);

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
        WE_ARE_ELEVATED.store(token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false), Ordering::Relaxed);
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
    let pass = !WE_ARE_ELEVATED.load(Ordering::Relaxed) && window_elevated(hwnd);
    hook::set_passthrough(pass);
    if LAST_PASSTHROUGH.swap(pass, Ordering::Relaxed) != pass {
        dlog!(
            "foreground window {} elevated: Ctrl+V {}",
            if pass { "is" } else { "is not" },
            if pass { "passes through" } else { "opens paste mode" }
        );
    }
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
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..n]);
    if !SHELL_CLASSES.contains(&class.as_str()) {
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
    let r = token_elevated(process).unwrap_or(true);
    unsafe {
        let _ = CloseHandle(process);
    }
    r
}

/// None if the token can't be read.
fn token_elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut elev = TOKEN_ELEVATION::default();
        let mut len = 0;
        let r = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut _),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        r.ok()?;
        Some(elev.TokenIsElevated != 0)
    }
}
