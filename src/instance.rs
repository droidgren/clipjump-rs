//! One instance per logon session.
//!
//! A named mutex decides. A second start finds the first one's window by class,
//! asks it to make sure its tray icon is present, tells the user and exits.

use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW, PostMessageW,
};
use windows::core::{PCWSTR, w};

use crate::app::{CLASS_NAME, WM_APP_ANOTHER_INSTANCE};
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
