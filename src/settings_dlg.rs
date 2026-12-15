//! The Settings dialog (PLAN.md §3, §4): a template in the `.rc` file, shown
//! modally. It edits a copy of the settings; the app saves and applies them.
//!
//! The values are checked with the same rules as the settings file, so the
//! dialog can never save a file that wouldn't load.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED, CheckDlgButton, EM_SETSEL, IsDlgButtonChecked};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CB_ADDSTRING, CB_GETCURSEL, CB_GETITEMDATA, CB_SETCURSEL, CB_SETITEMDATA, CBN_SELCHANGE, DestroyIcon,
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetDlgItem, GetDlgItemTextW, GetWindowLongPtrW, HICON, ICON_BIG,
    ICON_SMALL, IDCANCEL, IDOK, IDYES, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO, MessageBoxW,
    SendDlgItemMessageW, SendMessageW, SetDlgItemTextW, SetForegroundWindow, SetWindowLongPtrW, WM_COMMAND,
    WM_INITDIALOG, WM_SETICON,
};
use windows::core::PCWSTR;

use crate::hotkey::{self, Trigger};
use crate::res::{self, *};
use crate::settings::{self, Anchor, MAX_CLIPS_LIMIT, MAX_COORD, MAX_DELAY_MS, Settings};
use crate::wide::to_wide;
use crate::{dlog, strings};

/// How the dialog was closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Cancel,
    Save(Settings),
    /// "Edit settings file": open the file instead.
    EditFile,
}

struct Ctx {
    hinst: HINSTANCE,
    initial: Settings,
    /// Clips in the channel now, to warn before a lower limit deletes some.
    clips: usize,
    choice: Choice,
    /// Set on the dialog; destroyed when it closes.
    icons: Vec<HICON>,
}

/// The open dialog, so a second "Settings..." brings it to the front.
static OPEN: AtomicIsize = AtomicIsize::new(0);

/// Brings the dialog to the front if it is open; returns whether it was.
pub fn focus_if_open() -> bool {
    let h = OPEN.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = SetForegroundWindow(HWND(h as *mut _));
        }
    }
    h != 0
}

/// Modal; returns when the dialog closes. Don't hold app state borrowed across it.
pub fn show(hinst: HINSTANCE, current: &Settings, clips: usize) -> Choice {
    let mut ctx = Ctx { hinst, initial: current.clone(), clips, choice: Choice::Cancel, icons: Vec::new() };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_SETTINGS),
            None,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    OPEN.store(0, Ordering::Relaxed);
    for icon in ctx.icons.drain(..) {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
    if r <= 0 {
        dlog!("settings dialog: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return Choice::Cancel;
    }
    ctx.choice
}

fn set_text(hwnd: HWND, id: i32, s: &str) {
    let w = to_wide(s);
    unsafe {
        let _ = SetDlgItemTextW(hwnd, id, PCWSTR(w.as_ptr()));
    }
}

fn text(hwnd: HWND, id: i32) -> String {
    let mut buf = [0u16; 2048];
    let n = unsafe { GetDlgItemTextW(hwnd, id, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())]).trim().to_string()
}

fn set_check(hwnd: HWND, id: i32, on: bool) {
    unsafe {
        let _ = CheckDlgButton(hwnd, id, if on { BST_CHECKED } else { BST_UNCHECKED });
    }
}

fn checked(hwnd: HWND, id: i32) -> bool {
    unsafe { IsDlgButtonChecked(hwnd, id) == BST_CHECKED.0 }
}

fn combo_add(hwnd: HWND, id: i32, label: &str, data: usize) -> usize {
    let w = to_wide(label);
    unsafe {
        let i = SendDlgItemMessageW(hwnd, id, CB_ADDSTRING, WPARAM(0), LPARAM(w.as_ptr() as isize)).0 as usize;
        SendDlgItemMessageW(hwnd, id, CB_SETITEMDATA, WPARAM(i), LPARAM(data as isize));
        i
    }
}

fn combo_select(hwnd: HWND, id: i32, index: usize) {
    unsafe {
        SendDlgItemMessageW(hwnd, id, CB_SETCURSEL, WPARAM(index), LPARAM(0));
    }
}

/// The item data of the selected entry.
fn combo_value(hwnd: HWND, id: i32) -> Option<usize> {
    unsafe {
        let i = SendDlgItemMessageW(hwnd, id, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
        if i < 0 {
            return None;
        }
        Some(SendDlgItemMessageW(hwnd, id, CB_GETITEMDATA, WPARAM(i as usize), LPARAM(0)).0 as usize)
    }
}

fn anchor_label(a: Anchor) -> &'static str {
    match a {
        Anchor::Mouse => strings::ANCHOR_MOUSE,
        Anchor::Caret => strings::ANCHOR_CARET,
        Anchor::Fixed => strings::ANCHOR_FIXED,
    }
}

fn init(hwnd: HWND, ctx: &mut Ctx) {
    let s = &ctx.initial;
    set_text(hwnd, IDC_MAX_CLIPS, &s.max_clips.to_string());
    set_check(hwnd, IDC_STORE_DUPLICATES, s.store_duplicates);
    set_check(hwnd, IDC_COPY_TOAST, s.copy_toast);
    set_check(hwnd, IDC_COPY_BEEP, s.copy_beep);
    set_text(hwnd, IDC_IGNORE_APPS, &s.ignore_apps.join(", "));

    let mut keys: Vec<u32> = hotkey::all_keys().filter(|&vk| !settings::is_paste_mode_key(vk)).collect();
    if !keys.contains(&s.trigger.vk) {
        keys.push(s.trigger.vk);
    }
    for vk in keys {
        let i = combo_add(hwnd, IDC_TRIGGER, &Trigger { vk }.key_name(), vk as usize);
        if vk == s.trigger.vk {
            combo_select(hwnd, IDC_TRIGGER, i);
        }
    }
    set_check(hwnd, IDC_PRESERVE, s.preserve_position);
    for (n, a) in Anchor::ALL.into_iter().enumerate() {
        let i = combo_add(hwnd, IDC_ANCHOR, anchor_label(a), n);
        if a == s.preview_anchor {
            combo_select(hwnd, IDC_ANCHOR, i);
        }
    }
    set_text(hwnd, IDC_FIXED_X, &s.preview_x.to_string());
    set_text(hwnd, IDC_FIXED_Y, &s.preview_y.to_string());
    set_text(hwnd, IDC_DELAY, &s.preview_delay_ms.to_string());
    set_check(hwnd, IDC_RUN_AT_LOGIN, s.run_at_login);
    update_fixed(hwnd);

    unsafe {
        for (which, large) in [(ICON_SMALL, false), (ICON_BIG, true)] {
            if let Ok(icon) = res::load_app_icon(ctx.hinst, large) {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(icon.0 as isize)));
                ctx.icons.push(icon);
            }
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

fn selected_anchor(hwnd: HWND) -> Anchor {
    combo_value(hwnd, IDC_ANCHOR).and_then(|i| Anchor::ALL.get(i).copied()).unwrap_or(Anchor::Mouse)
}

/// X and Y apply only to a fixed position.
fn update_fixed(hwnd: HWND) {
    let on = selected_anchor(hwnd) == Anchor::Fixed;
    for id in [IDC_FIXED_X, IDC_FIXED_Y, IDC_X_LABEL, IDC_Y_LABEL] {
        unsafe {
            if let Ok(h) = GetDlgItem(Some(hwnd), id) {
                let _ = EnableWindow(h, on);
            }
        }
    }
}

/// A field that failed its check: which control, and the message.
struct Invalid(i32, String);

fn number(hwnd: HWND, id: i32, what: &str, lo: i64, hi: i64) -> Result<i64, Invalid> {
    text(hwnd, id)
        .parse::<i64>()
        .ok()
        .filter(|v| (lo..=hi).contains(v))
        .ok_or_else(|| Invalid(id, strings::invalid_field(what, &format!("must be a whole number from {lo} to {hi}"))))
}

/// The settings as the dialog shows them, checked.
fn read(hwnd: HWND, initial: &Settings) -> Result<Settings, Invalid> {
    let max_clips = number(hwnd, IDC_MAX_CLIPS, strings::FIELD_MAX_CLIPS, 0, MAX_CLIPS_LIMIT as i64)? as u32;
    let ignore_apps: Vec<String> = text(hwnd, IDC_IGNORE_APPS)
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    for app in &ignore_apps {
        settings::check_app_name(app)
            .map_err(|e| Invalid(IDC_IGNORE_APPS, strings::invalid_field(strings::FIELD_IGNORE_APPS, &e)))?;
    }
    let trigger = combo_value(hwnd, IDC_TRIGGER).map(|vk| Trigger { vk: vk as u32 }).unwrap_or(initial.trigger);
    let preview_anchor = selected_anchor(hwnd);
    let (preview_x, preview_y) = if preview_anchor == Anchor::Fixed {
        let c = MAX_COORD as i64;
        (
            number(hwnd, IDC_FIXED_X, strings::FIELD_X, -c, c)? as i32,
            number(hwnd, IDC_FIXED_Y, strings::FIELD_Y, -c, c)? as i32,
        )
    } else {
        // Ignored, and greyed out: keep what the file had.
        (initial.preview_x, initial.preview_y)
    };
    Ok(Settings {
        max_clips,
        store_duplicates: checked(hwnd, IDC_STORE_DUPLICATES),
        copy_toast: checked(hwnd, IDC_COPY_TOAST),
        copy_beep: checked(hwnd, IDC_COPY_BEEP),
        ignore_apps,
        trigger,
        preserve_position: checked(hwnd, IDC_PRESERVE),
        preview_delay_ms: number(hwnd, IDC_DELAY, strings::FIELD_DELAY, 0, MAX_DELAY_MS as i64)? as u32,
        preview_anchor,
        preview_x,
        preview_y,
        run_at_login: checked(hwnd, IDC_RUN_AT_LOGIN),
    })
}

fn message(hwnd: HWND, text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    let t = to_wide(text);
    let c = to_wide(strings::SETTINGS_TITLE);
    unsafe { MessageBoxW(Some(hwnd), PCWSTR(t.as_ptr()), PCWSTR(c.as_ptr()), flags).0 }
}

/// OK: check, confirm a limit that deletes clips, and close.
fn on_ok(hwnd: HWND, ctx: &mut Ctx) {
    let s = match read(hwnd, &ctx.initial) {
        Ok(s) => s,
        Err(Invalid(id, msg)) => {
            message(hwnd, &msg, MB_OK | MB_ICONWARNING);
            unsafe {
                if let Ok(h) = GetDlgItem(Some(hwnd), id) {
                    let _ = SetFocus(Some(h));
                    SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            }
            return;
        }
    };
    if s.max_clips > 0 && s.max_clips != ctx.initial.max_clips && ctx.clips > s.max_clips as usize {
        let r = message(hwnd, &strings::confirm_trim(ctx.clips, s.max_clips), MB_YESNO | MB_ICONQUESTION);
        if r != IDYES.0 {
            return;
        }
    }
    ctx.choice = Choice::Save(s);
    unsafe {
        let _ = EndDialog(hwnd, 1);
    }
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
                OPEN.store(hwnd.0 as isize, Ordering::Relaxed);
                init(hwnd, &mut *(lparam.0 as *mut Ctx));
                1
            }
            WM_COMMAND => {
                let ctx = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ctx;
                if ctx.is_null() {
                    return 0;
                }
                let ctx = &mut *ctx;
                let id = (wparam.0 & 0xFFFF) as i32;
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                match id {
                    _ if id == IDOK.0 => on_ok(hwnd, ctx),
                    _ if id == IDCANCEL.0 => {
                        let _ = EndDialog(hwnd, 1);
                    }
                    IDC_EDIT_FILE => {
                        ctx.choice = Choice::EditFile;
                        let _ = EndDialog(hwnd, 1);
                    }
                    IDC_ANCHOR if code == CBN_SELCHANGE => update_fixed(hwnd),
                    _ => return 0,
                }
                1
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{CreateDialogParamW, DestroyWindow};

    /// Creates the dialog from the embedded template (hidden), fills it from
    /// settings and reads them back: every control is wired both ways.
    #[test]
    fn dialog_round_trip() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let initial = Settings {
            max_clips: 40,
            store_duplicates: true,
            copy_toast: false,
            copy_beep: true,
            ignore_apps: vec!["KeePass.exe".into(), "Other.EXE".into()],
            trigger: Trigger { vk: 0x7B },
            preserve_position: false,
            preview_delay_ms: 150,
            preview_anchor: Anchor::Fixed,
            preview_x: -1200,
            preview_y: 30,
            run_at_login: true,
        };
        for s in [initial, Settings::default()] {
            let mut ctx = Ctx { hinst, initial: s.clone(), clips: 0, choice: Choice::Cancel, icons: Vec::new() };
            let hwnd = unsafe {
                CreateDialogParamW(
                    Some(hinst),
                    res::int_resource(IDD_SETTINGS),
                    None,
                    Some(dlg_proc),
                    LPARAM(&mut ctx as *mut Ctx as isize),
                )
            }
            .expect("the dialog template is embedded");
            let back = read(hwnd, &s).map_err(|Invalid(id, m)| format!("{id}: {m}"));
            unsafe {
                let _ = DestroyWindow(hwnd);
                for icon in ctx.icons.drain(..) {
                    let _ = DestroyIcon(icon);
                }
            }
            OPEN.store(0, Ordering::Relaxed);
            assert_eq!(back, Ok(s));
        }
    }
}
