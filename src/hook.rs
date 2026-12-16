//! The low-level keyboard hook (PLAN.md §4, §5.3) on its own thread.
//!
//! The hook callback must return fast, or Windows silently removes it
//! (`LowLevelHooksTimeout`). It only reads and writes atomics and posts
//! messages to the app window; it never locks, allocates or does I/O. The app
//! (UI thread) does the real work.
//!
//! What it does:
//! - **Trigger.** The trigger key (V, or the `trigger` setting) pressed with
//!   Ctrl held, and no Shift, Alt or Win: opens paste mode. The key is
//!   swallowed. AltGr (Ctrl+RAlt) never triggers. Nothing triggers while the
//!   app is disabled.
//! - **In paste mode.** The paste-mode keys (`pastemode::key_for_vk`) are
//!   swallowed and sent to the app. Other keys pass through.
//! - **Release.** When the last Ctrl key goes up, paste mode ends. Modifier
//!   events are never swallowed, and a key-up is swallowed only if its key-down
//!   was, so nothing is left stuck down in the target app.
//! - **Prompts.** While the app shows a prompt that waits for a key (Action
//!   Mode, Delete all, a protected channel), the keys it lists are swallowed
//!   and sent to the app when pressed without Ctrl, Alt or Win. Other keys
//!   pass through, as with the original's `TT_Console`.
//! - **Search.** While the search box of search-paste mode is open, every
//!   key passes through to it, and releasing Ctrl doesn't end paste mode.
//! - **Win shortcuts** (`win_shortcuts`). Win+C and Win+X are swallowed and
//!   sent to the app, which copies or cuts with Ctrl+C or Ctrl+X and records
//!   it. A Ctrl+C or Ctrl+X the user presses passes through, and the app is
//!   told so it doesn't record that copy.
//! - **Injected keys** pass through untouched: ours (tagged with `INJECT_TAG`)
//!   and those of other programs (AutoHotkey, remote tools).

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LCONTROL, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PM_NOREMOVE, PeekMessageW,
    PostMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN,
    WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};
use windows::core::PCWSTR;

use crate::dlog;
use crate::pastemode::{VK_V, key_for_vk};

/// `dwExtraInfo` of the input we send, so the hook lets it through.
pub const INJECT_TAG: usize = 0x434A_5253; // "CJRS"

/// `wParam` of the message posted to the app window.
pub const EV_TRIGGER: usize = 1;
/// `lParam` is the virtual-key code.
pub const EV_KEY: usize = 2;
/// `lParam` is 1 if Shift was down.
pub const EV_RELEASE: usize = 3;
/// A key of the open prompt; `lParam` is the virtual-key code.
pub const EV_PROMPT_KEY: usize = 4;
/// Win+C or Win+X with `win_shortcuts`; `lParam` is C or X.
pub const EV_WIN_COPY: usize = 5;
/// Ctrl+C or Ctrl+X with `win_shortcuts`: not to be recorded.
pub const EV_NATIVE_COPY: usize = 6;

const MODE_IDLE: u8 = 0;
const MODE_ACTIVE: u8 = 1;
const MODE_SEARCH: u8 = 2;

/// Asks the hook thread to install a fresh hook.
const WM_HOOK_REINSTALL: u32 = WM_APP + 1;

static MODE: AtomicU8 = AtomicU8::new(MODE_IDLE);
static TRIGGER_VK: AtomicU32 = AtomicU32::new(VK_V);
/// The foreground window can't receive our paste (elevated): let Ctrl+V through.
static PASSTHROUGH: AtomicBool = AtomicBool::new(false);
/// Off while Clipjump Rust is disabled (tray menu): the trigger passes through.
static ENABLED: AtomicBool = AtomicBool::new(true);
/// The `win_shortcuts` setting.
static WIN_SHORTCUTS: AtomicBool = AtomicBool::new(false);
static NOTIFY_HWND: AtomicIsize = AtomicIsize::new(0);
static NOTIFY_MSG: AtomicU32 = AtomicU32::new(0);
/// `KBDLLHOOKSTRUCT::time` of the last event the hook saw (watchdog).
static LAST_EVENT_TIME: AtomicU32 = AtomicU32::new(0);
/// Keys whose key-down was swallowed, so their key-up is swallowed too.
static SWALLOWED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// The keys the open prompt waits for; all clear when there is none.
static PROMPT_KEYS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn swallowed_mark(vk: u32) {
    SWALLOWED[(vk as usize >> 6) & 3].fetch_or(1 << (vk & 63), Ordering::Relaxed);
}

/// Clears the mark and says whether it was set.
fn swallowed_take(vk: u32) -> bool {
    let bit = 1u64 << (vk & 63);
    SWALLOWED[(vk as usize >> 6) & 3].fetch_and(!bit, Ordering::Relaxed) & bit != 0
}

fn is_prompt_key(vk: u32) -> bool {
    PROMPT_KEYS[(vk as usize >> 6) & 3].load(Ordering::Relaxed) & (1 << (vk & 63)) != 0
}

/// A prompt is open: these keys are swallowed and sent to the app
/// (`EV_PROMPT_KEY`) until `clear_prompt`.
pub fn set_prompt(keys: &[u32]) {
    let mut mask = [0u64; 4];
    for &vk in keys {
        mask[(vk as usize >> 6) & 3] |= 1 << (vk & 63);
    }
    for (slot, bits) in PROMPT_KEYS.iter().zip(mask) {
        slot.store(bits, Ordering::Relaxed);
    }
}

pub fn clear_prompt() {
    set_prompt(&[]);
}

fn down(vk: u16) -> bool {
    (unsafe { GetAsyncKeyState(vk as i32) }) < 0
}

fn post(ev: usize, arg: isize) {
    let hwnd = NOTIFY_HWND.load(Ordering::Relaxed);
    if hwnd != 0 {
        unsafe {
            let _ =
                PostMessageW(Some(HWND(hwnd as *mut _)), NOTIFY_MSG.load(Ordering::Relaxed), WPARAM(ev), LPARAM(arg));
        }
    }
}

/// True while paste mode is open as far as the hook knows: the Ctrl key that
/// opened it hasn't been released yet.
pub fn is_active() -> bool {
    MODE.load(Ordering::Relaxed) == MODE_ACTIVE
}

/// Paste mode was closed by the app (Ctrl release missed, session locked, or
/// a key such as S that closes it).
pub fn set_idle() {
    MODE.store(MODE_IDLE, Ordering::Relaxed);
}

/// The search box is open: keys go to it, and Ctrl may be released.
pub fn set_search() {
    MODE.store(MODE_SEARCH, Ordering::Relaxed);
}

/// Back from the search box to paste mode, with Ctrl held.
pub fn set_active() {
    MODE.store(MODE_ACTIVE, Ordering::Relaxed);
}

pub fn set_passthrough(on: bool) {
    PASSTHROUGH.store(on, Ordering::Relaxed);
}

pub fn passthrough() -> bool {
    PASSTHROUGH.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn set_win_shortcuts(on: bool) {
    WIN_SHORTCUTS.store(on, Ordering::Relaxed);
}

/// The key that opens paste mode with Ctrl (the `trigger` setting).
pub fn set_trigger(vk: u32) {
    TRIGGER_VK.store(vk, Ordering::Relaxed);
}

pub fn last_event_time() -> u32 {
    LAST_EVENT_TIME.load(Ordering::Relaxed)
}

const VK_C: u32 = 0x43;
const VK_X: u32 = 0x58;

/// AltGr sends a fake left Ctrl with this scan code (0x21D).
const ALTGR_FAKE_CTRL_SCAN: u32 = 0x200;

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if handle(wparam.0 as u32, kb) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Decides one event; true = swallow it.
fn handle(msg: u32, kb: &KBDLLHOOKSTRUCT) -> bool {
    LAST_EVENT_TIME.store(kb.time, Ordering::Relaxed);
    if kb.dwExtraInfo == INJECT_TAG || kb.flags.contains(LLKHF_INJECTED) {
        return false;
    }
    let vk = kb.vkCode;
    let mode = MODE.load(Ordering::Relaxed);
    let active = mode == MODE_ACTIVE;
    match msg {
        WM_KEYUP | WM_SYSKEYUP => {
            if swallowed_take(vk) {
                return true;
            }
            let is_ctrl = vk == VK_LCONTROL.0 as u32 || vk == VK_RCONTROL.0 as u32 || vk == VK_CONTROL.0 as u32;
            if active && is_ctrl && kb.scanCode & ALTGR_FAKE_CTRL_SCAN == 0 {
                // The async state of the key going up isn't updated yet; check the other one.
                let other = if vk == VK_RCONTROL.0 as u32 { VK_LCONTROL } else { VK_RCONTROL };
                if !down(other.0) {
                    MODE.store(MODE_IDLE, Ordering::Relaxed);
                    post(EV_RELEASE, down(VK_SHIFT.0) as isize);
                }
            }
            false
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if mode == MODE_SEARCH {
                return false;
            }
            let trigger = TRIGGER_VK.load(Ordering::Relaxed);
            if active {
                if key_for_vk(vk, trigger).is_some() {
                    swallowed_mark(vk);
                    post(EV_KEY, vk as isize);
                    return true;
                }
                return false;
            }
            if is_prompt_key(vk) && !down(VK_CONTROL.0) && !down(VK_MENU.0) && !down(VK_LWIN.0) && !down(VK_RWIN.0) {
                swallowed_mark(vk);
                post(EV_PROMPT_KEY, vk as isize);
                return true;
            }
            if (vk == VK_C || vk == VK_X)
                && WIN_SHORTCUTS.load(Ordering::Relaxed)
                && ENABLED.load(Ordering::Relaxed)
                && !down(VK_MENU.0)
            {
                let win = down(VK_LWIN.0) || down(VK_RWIN.0);
                let ctrl = down(VK_CONTROL.0);
                if win && !ctrl {
                    swallowed_mark(vk);
                    post(EV_WIN_COPY, vk as isize);
                    return true;
                }
                if ctrl && !win {
                    post(EV_NATIVE_COPY, vk as isize);
                }
                return false;
            }
            if vk == trigger
                && ENABLED.load(Ordering::Relaxed)
                && !PASSTHROUGH.load(Ordering::Relaxed)
                && down(VK_CONTROL.0)
                && !down(VK_MENU.0)
                && !down(VK_SHIFT.0)
                && !down(VK_LWIN.0)
                && !down(VK_RWIN.0)
            {
                MODE.store(MODE_ACTIVE, Ordering::Relaxed);
                swallowed_mark(vk);
                post(EV_TRIGGER, 0);
                return true;
            }
            false
        }
        _ => false,
    }
}

/// The hook thread. Dropping it removes the hook and stops the thread.
pub struct Hook {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Hook {
    /// Installs the hook on a new thread; it posts `notify_msg` to `notify`
    /// with an `EV_*` code in wParam.
    pub fn start(notify: HWND, notify_msg: u32) -> Result<Hook, String> {
        NOTIFY_HWND.store(notify.0 as isize, Ordering::Relaxed);
        NOTIFY_MSG.store(notify_msg, Ordering::Relaxed);
        MODE.store(MODE_IDLE, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("hook".into())
            .spawn(move || run(tx))
            .map_err(|e| format!("cannot start the keyboard hook thread: {e}"))?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Hook { thread_id, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("the keyboard hook thread stopped".into()),
        }
    }

    /// Replaces the hook with a fresh one (watchdog).
    pub fn reinstall(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_HOOK_REINSTALL, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        NOTIFY_HWND.store(0, Ordering::Relaxed);
    }
}

fn install() -> windows::core::Result<HHOOK> {
    unsafe {
        let hinst = HINSTANCE(GetModuleHandleW(PCWSTR::null())?.0);
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(hinst), 0)
    }
}

fn run(ready: mpsc::Sender<Result<u32, String>>) {
    unsafe {
        // The hook runs on this thread; it must never wait behind anything.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        // Create the message queue before anyone posts to it.
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let mut hook = match install() {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(format!("cannot install the keyboard hook: {e}")));
                return;
            }
        };
        let _ = ready.send(Ok(GetCurrentThreadId()));
        dlog!("keyboard hook installed");
        // LL hooks are called through this thread's message loop.
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.hwnd.is_invalid() && msg.message == WM_HOOK_REINSTALL {
                match install() {
                    Ok(new) => {
                        let _ = UnhookWindowsHookEx(hook);
                        hook = new;
                        dlog!("keyboard hook reinstalled");
                    }
                    Err(e) => dlog!("keyboard hook reinstall failed: {e}"),
                }
            }
        }
        let _ = UnhookWindowsHookEx(hook);
        dlog!("keyboard hook removed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swallowed_set() {
        for vk in [0u32, 0x41, 0x56, 0xBD, 0xFF] {
            assert!(!swallowed_take(vk));
            swallowed_mark(vk);
            assert!(swallowed_take(vk));
            assert!(!swallowed_take(vk));
        }
        swallowed_mark(0x41);
        swallowed_mark(0x42);
        assert!(swallowed_take(0x42));
        assert!(swallowed_take(0x41));
    }

    #[test]
    fn prompt_keys() {
        set_prompt(&[0x59, 0x4E, 0x1B, 0x2D, 0x70]);
        for vk in [0x59, 0x4E, 0x1B, 0x2D, 0x70] {
            assert!(is_prompt_key(vk), "{vk:#x}");
        }
        assert!(!is_prompt_key(0x41));
        clear_prompt();
        assert!(!is_prompt_key(0x59));
    }
}
