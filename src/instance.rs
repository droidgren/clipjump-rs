//! One instance per logon session.
//!
//! A named mutex decides. A second start finds the first one's window by class,
//! asks it to make sure its tray icon is present, tells the user and exits.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowThreadProcessId, IsWindow, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    PostMessageW, RegisterWindowMessageW,
};
use windows::core::{PCWSTR, w};

use crate::app::{CLASS_NAME, EXIT_MESSAGE, WM_APP_ANOTHER_INSTANCE};
use crate::strings;
use crate::wide::to_wide;

const MUTEX_NAME: PCWSTR = w!("Local\\clipjump-rs");

/// Holds the mutex for the life of the process.
pub struct Guard(Option<HANDLE>);

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(h) = self.0.take() {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

pub enum Acquire {
    First(Guard),
    AlreadyRunning,
}

pub fn acquire() -> Acquire {
    match unsafe { CreateMutexW(None, false, MUTEX_NAME) } {
        Ok(h) => {
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    let _ = CloseHandle(h);
                }
                Acquire::AlreadyRunning
            } else {
                Acquire::First(Guard(Some(h)))
            }
        }
        // The mutex exists but was created with a DACL we can't open (another
        // integrity level): still a running instance.
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => Acquire::AlreadyRunning,
        // Anything else: run anyway rather than refuse to start.
        Err(e) => {
            crate::dlog!("CreateMutexW failed: {e}; running without the single-instance guard");
            Acquire::First(Guard(None))
        }
    }
}

/// How long `--exit` waits for the running copy to end.
const EXIT_WAIT: Duration = Duration::from_secs(5);

/// `--exit` (PLAN.md §3 v0.7, for the setup): asks the copy running in this
/// session to exit, as from its tray menu, and waits for it. Returns the exit
/// code: 0 if none was running or it exited, 1 if it is still running. Touches
/// no files and shows nothing.
pub fn request_exit() -> i32 {
    unsafe {
        let Ok(hwnd) = FindWindowW(CLASS_NAME, PCWSTR::null()) else { return 0 };
        let msg = RegisterWindowMessageW(EXIT_MESSAGE);
        if msg == 0 {
            return 1;
        }
        // Waiting on the process covers what it does after its window is
        // gone (closing the database). SYNCHRONIZE is granted across
        // integrity levels, so this works for the UI-access copy too.
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = if pid != 0 { OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok() } else { None };
        let posted = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0)).is_ok();
        let exited = match process {
            Some(h) => {
                let ended = posted && WaitForSingleObject(h, EXIT_WAIT.as_millis() as u32) == WAIT_OBJECT_0;
                let _ = CloseHandle(h);
                ended
            }
            None if posted => {
                let start = Instant::now();
                loop {
                    if !IsWindow(Some(hwnd)).as_bool() {
                        break true;
                    }
                    if start.elapsed() >= EXIT_WAIT {
                        break false;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            None => false,
        };
        if exited { 0 } else { 1 }
    }
}

/// `--after <pid>`: waits up to 10 s for the copy that restarted us to end,
/// so its database and single-instance mutex are free.
pub fn wait_for(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, 10_000);
            let _ = CloseHandle(h);
        }
    }
}

/// Called in the second instance before it exits.
pub fn notify_running() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASS_NAME, PCWSTR::null()) {
            let _ = PostMessageW(Some(hwnd), WM_APP_ANOTHER_INSTANCE, Default::default(), Default::default());
        }
        let text = to_wide(strings::ALREADY_RUNNING);
        let caption = to_wide(strings::APP_NAME);
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}
