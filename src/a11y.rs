//! Screen readers (PLAN.md decision 25): the popup, which never takes the
//! focus, says what it shows with a UI Automation notification.
//!
//! Each popup window answers `WM_GETOBJECT` with a minimal
//! `IRawElementProviderSimple` (its name is the text shown), and each new
//! text is raised with `UiaRaiseNotificationEvent`, so Narrator, NVDA and
//! JAWS read it although the focus stays in the program you paste into.
//!
//! `UIAutomationCore.dll` is loaded only when it can matter: once Windows says
//! a screen reader is running (`SPI_GETSCREENREADER`), or once a UI Automation
//! client has asked a popup for its provider. Without one, nothing is loaded
//! and the exe imports nothing new.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    IRawElementProviderSimple, IRawElementProviderSimple_Impl, NotificationKind, NotificationKind_Other,
    NotificationProcessing, NotificationProcessing_ImportantMostRecent, ProviderOptions,
    ProviderOptions_ServerSideProvider, ProviderOptions_UseComThreading, UIA_ControlTypePropertyId, UIA_NamePropertyId,
    UIA_PATTERN_ID, UIA_PROPERTY_ID, UIA_ToolTipControlTypeId, UiaRootObjectId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETSCREENREADER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, BSTR, HRESULT, IUnknown, Interface, PCSTR, implement, w};

use crate::dlog;

/// The longest text announced, in characters.
const MAX_CHARS: usize = 1000;

type ClientsAreListening = unsafe extern "system" fn() -> BOOL;
type HostProviderFromHwnd = unsafe extern "system" fn(HWND, *mut *mut c_void) -> HRESULT;
type ReturnRawElementProvider = unsafe extern "system" fn(HWND, WPARAM, LPARAM, *mut c_void) -> LRESULT;
type RaiseNotificationEvent = unsafe extern "system" fn(
    *mut c_void,
    NotificationKind,
    NotificationProcessing,
    *mut c_void,
    *mut c_void,
) -> HRESULT;

/// The four functions used, from `UIAutomationCore.dll`.
struct Api {
    clients_are_listening: ClientsAreListening,
    host_provider_from_hwnd: HostProviderFromHwnd,
    return_raw_element_provider: ReturnRawElementProvider,
    raise_notification_event: RaiseNotificationEvent,
}

/// Loads the library once; None if it can't be (logged).
fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let r = load();
        match &r {
            Ok(_) => dlog!("UI Automation loaded, for screen readers"),
            Err(e) => dlog!("UI Automation: {e}"),
        }
        r.ok()
    })
    .as_ref()
}

#[allow(clippy::missing_transmute_annotations)] // each target type is the field's type
fn load() -> Result<Api, String> {
    let lib = unsafe { LoadLibraryExW(w!("UIAutomationCore.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(|e| format!("UIAutomationCore.dll could not be loaded: {e}"))?;
    // The module stays loaded for the life of the process.
    macro_rules! f {
        ($name:literal) => {{
            let p = unsafe { GetProcAddress(lib, PCSTR(concat!($name, "\0").as_ptr())) }
                .ok_or_else(|| format!("UIAutomationCore.dll has no function {}", $name))?;
            // SAFETY: the export has the signature of the field it fills.
            unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(p) }
        }};
    }
    Ok(Api {
        clients_are_listening: f!("UiaClientsAreListening"),
        host_provider_from_hwnd: f!("UiaHostProviderFromHwnd"),
        return_raw_element_provider: f!("UiaReturnRawElementProvider"),
        raise_notification_event: f!("UiaRaiseNotificationEvent"),
    })
}

/// Whether Windows says a screen reader is running.
fn screen_reader() -> bool {
    let mut on = BOOL(0);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETSCREENREADER,
            0,
            Some(&mut on as *mut BOOL as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    ok && on.as_bool()
}

/// The provider of one popup window: its name is the text shown.
#[implement(IRawElementProviderSimple)]
struct Provider {
    /// The window, as a number: COM objects must be Send and Sync.
    hwnd: isize,
    name: Arc<Mutex<String>>,
}

impl IRawElementProviderSimple_Impl for Provider_Impl {
    fn ProviderOptions(&self) -> windows::core::Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }

    fn GetPatternProvider(&self, _id: UIA_PATTERN_ID) -> windows::core::Result<IUnknown> {
        // No patterns: a null pointer with S_OK.
        Err(windows::core::Error::empty())
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> windows::core::Result<VARIANT> {
        Ok(if id == UIA_NamePropertyId {
            let name = self.name.lock().map(|n| n.clone()).unwrap_or_default();
            VARIANT::from(BSTR::from(name))
        } else if id == UIA_ControlTypePropertyId {
            VARIANT::from(UIA_ToolTipControlTypeId.0)
        } else {
            VARIANT::default()
        })
    }

    fn HostRawElementProvider(&self) -> windows::core::Result<IRawElementProviderSimple> {
        let api = api().ok_or_else(windows::core::Error::empty)?;
        let mut p: *mut c_void = std::ptr::null_mut();
        unsafe { (api.host_provider_from_hwnd)(HWND(self.hwnd as *mut c_void), &mut p) }.ok()?;
        if p.is_null() {
            return Err(windows::core::Error::empty());
        }
        // SAFETY: an owned reference, returned by UiaHostProviderFromHwnd.
        Ok(unsafe { IRawElementProviderSimple::from_raw(p) })
    }
}

/// A popup's provider and its name, shared with the provider.
#[derive(Clone)]
struct Entry {
    hwnd: HWND,
    provider: IRawElementProviderSimple,
    name: Arc<Mutex<String>>,
}

impl Entry {
    fn set_name(&self, text: &str) {
        if let Ok(mut n) = self.name.lock() {
            *n = text.to_string();
        }
    }
}

thread_local! {
    /// Each popup window's provider, made when first needed.
    static PROVIDERS: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

fn known(hwnd: HWND) -> Option<Entry> {
    PROVIDERS.with_borrow(|list| list.iter().find(|e| e.hwnd == hwnd).cloned())
}

fn provider(hwnd: HWND) -> Entry {
    if let Some(e) = known(hwnd) {
        return e;
    }
    let name = Arc::new(Mutex::new(String::new()));
    let provider = Provider { hwnd: hwnd.0 as isize, name: name.clone() }.into();
    let e = Entry { hwnd, provider, name };
    PROVIDERS.with_borrow_mut(|list| list.push(e.clone()));
    e
}

/// The popup's window procedure calls this for `WM_GETOBJECT`; Some is the
/// answer, None means "let DefWindowProc answer".
pub fn on_get_object(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if lparam.0 as i32 != UiaRootObjectId {
        return None;
    }
    let api = api()?;
    static ASKED: OnceLock<()> = OnceLock::new();
    if ASKED.set(()).is_ok() {
        dlog!("a UI Automation client asked for the popup");
    }
    let e = provider(hwnd);
    Some(unsafe { (api.return_raw_element_provider)(hwnd, wparam, lparam, e.provider.as_raw()) })
}

/// Says `text` with a screen reader, if one listens. The newest text replaces
/// any not yet said by the same window.
pub fn announce(hwnd: HWND, text: &str) {
    let text = speakable(text);
    if text.is_empty() {
        return;
    }
    // Keep the name current for clients that ask later, even when no
    // notification is raised.
    let known = known(hwnd);
    if let Some(e) = &known {
        e.set_name(&text);
    }
    if known.is_none() && !screen_reader() {
        return;
    }
    let Some(api) = api() else { return };
    if !unsafe { (api.clients_are_listening)() }.as_bool() {
        return;
    }
    let e = known.unwrap_or_else(|| provider(hwnd));
    e.set_name(&text);
    let display = BSTR::from(text.as_str());
    let activity = BSTR::from("clipjump-rs.popup");
    let hr = unsafe {
        (api.raise_notification_event)(
            e.provider.as_raw(),
            NotificationKind_Other,
            NotificationProcessing_ImportantMostRecent,
            std::mem::transmute_copy(&display),
            std::mem::transmute_copy(&activity),
        )
    };
    if hr.is_err() {
        dlog!("UiaRaiseNotificationEvent: {hr:?}");
    }
}

/// Forgets a window's provider (the window is being destroyed).
pub fn forget(hwnd: HWND) {
    PROVIDERS.with_borrow_mut(|list| list.retain(|e| e.hwnd != hwnd));
}

/// The text to say: the lines joined with ". ", without the separators and
/// symbols that only arrange the popup, at most `MAX_CHARS` characters.
pub fn speakable(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !out.is_empty() {
            let ends = out.ends_with(['.', '!', '?', ':']);
            out.push_str(if ends { " " } else { ". " });
        }
        out.push_str(&line.replace(" \u{00B7} ", ", "));
    }
    if out.chars().count() > MAX_CHARS {
        out = out.chars().take(MAX_CHARS).collect();
        out.push('\u{2026}');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speakable_text() {
        assert_eq!(speakable("Channel 0 \u{00B7} 1 of 3\nhello\n\nworld"), "Channel 0, 1 of 3. hello. world");
        assert_eq!(speakable("Done.\nNext"), "Done. Next");
        assert_eq!(speakable("  \n "), "");
        let long = "a".repeat(MAX_CHARS + 5);
        assert_eq!(speakable(&long).chars().count(), MAX_CHARS + 1);
    }
}
