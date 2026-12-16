//! The Settings dialog (PLAN.md §3, §4): a template in the `.rc` file, shown
//! modally. It edits a copy of the settings; the app saves and applies them.
//!
//! The values are checked with the same rules as the settings file, so the
//! dialog can never save a file that wouldn't load.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CBN_SELCHANGE, DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, IDYES,
    MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, WM_COMMAND,
    WM_INITDIALOG,
};

use crate::dlg::{self, checked, combo_add, combo_select, combo_value, set_check, set_text, text};
use crate::formats::Format;
use crate::hotkey::{self, Trigger};
use crate::model::history_cutoff;
use crate::res::{self, *};
use crate::settings::{self, Anchor, MAX_CLIPS_LIMIT, MAX_COORD, MAX_DELAY_MS, MAX_KEEP_DAYS, Settings};
use crate::{dlog, strings};

/// How the dialog was closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Cancel,
    Save(Settings),
    /// "Edit settings file": open the file instead.
    EditFile,
}

struct Ctx<'a> {
    hinst: HINSTANCE,
    initial: Settings,
    /// Clips in the channel now, to warn before a lower limit deletes some.
    clips: usize,
    /// When each history entry was copied, to warn before fewer days delete
    /// some.
    history: &'a [i64],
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
pub fn show(hinst: HINSTANCE, current: &Settings, clips: usize, history: &[i64]) -> Choice {
    let mut ctx = Ctx { hinst, initial: current.clone(), clips, history, choice: Choice::Cancel, icons: Vec::new() };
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
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("settings dialog: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return Choice::Cancel;
    }
    ctx.choice
}

/// The formats the Settings dialog offers as the default, after "None".
fn default_formats() -> impl Iterator<Item = Format> {
    Format::ALL.into_iter().filter(|f| f.cyclable())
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
    // Item data: 0 = none, else 1 + the index in Format::ALL.
    let i = combo_add(hwnd, IDC_DEFAULT_FORMAT, strings::DEFAULT_FORMAT_NONE, 0);
    combo_select(hwnd, IDC_DEFAULT_FORMAT, i);
    for f in default_formats() {
        let data = 1 + Format::ALL.iter().position(|&x| x == f).expect("in ALL");
        let i = combo_add(hwnd, IDC_DEFAULT_FORMAT, f.name(), data);
        if s.default_format == Some(f) {
            combo_select(hwnd, IDC_DEFAULT_FORMAT, i);
        }
    }
    set_check(hwnd, IDC_REVERT_FORMAT, s.revert_format);
    set_check(hwnd, IDC_RUN_AT_LOGIN, s.run_at_login);
    set_text(hwnd, IDC_KEEP_DAYS, &s.keep_days.to_string());
    set_check(hwnd, IDC_STORE_IMAGES, s.store_images);
    set_check(hwnd, IDC_CLOSE_AFTER_PASTE, s.close_after_paste);
    for (id, key) in hotkey_fields(s) {
        set_text(hwnd, id, &hotkey::hotkey_text(key));
    }
    update_fixed(hwnd);

    ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
    unsafe {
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
        dlg::enable(hwnd, id, on);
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

/// The global hotkey edits and their values.
fn hotkey_fields(s: &Settings) -> [(i32, Option<hotkey::Hotkey>); 4] {
    [
        (IDC_ACTION_MODE_KEY, s.action_mode_key),
        (IDC_PITSWAP_KEY, s.pitswap_key),
        (IDC_ONE_TIME_STOP_KEY, s.one_time_stop_key),
        (IDC_HISTORY_KEY, s.history_key),
    ]
}

fn hotkey_field(hwnd: HWND, id: i32, what: &str) -> Result<Option<hotkey::Hotkey>, Invalid> {
    settings::check_hotkey(&text(hwnd, id)).map_err(|e| Invalid(id, strings::invalid_field(what, &e)))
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
    let action_mode_key = hotkey_field(hwnd, IDC_ACTION_MODE_KEY, strings::FIELD_ACTION_MODE)?;
    let pitswap_key = hotkey_field(hwnd, IDC_PITSWAP_KEY, strings::FIELD_PITSWAP)?;
    let one_time_stop_key = hotkey_field(hwnd, IDC_ONE_TIME_STOP_KEY, strings::FIELD_ONE_TIME_STOP)?;
    let history_key = hotkey_field(hwnd, IDC_HISTORY_KEY, strings::FIELD_HISTORY_KEY)?;
    let keep_days = number(hwnd, IDC_KEEP_DAYS, strings::FIELD_KEEP_DAYS, 0, MAX_KEEP_DAYS as i64)? as u32;
    let s = Settings {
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
        default_format: combo_value(hwnd, IDC_DEFAULT_FORMAT)
            .and_then(|d| d.checked_sub(1))
            .and_then(|i| Format::ALL.get(i).copied()),
        revert_format: checked(hwnd, IDC_REVERT_FORMAT),
        // Only in the file.
        cycle_formats: initial.cycle_formats.clone(),
        run_at_login: checked(hwnd, IDC_RUN_AT_LOGIN),
        action_mode_key,
        pitswap_key,
        one_time_stop_key,
        history_key,
        keep_days,
        store_images: checked(hwnd, IDC_STORE_IMAGES),
        close_after_paste: checked(hwnd, IDC_CLOSE_AFTER_PASTE),
    };
    if let Some((name, e)) = settings::hotkey_clash(&s) {
        let (id, what) = match name {
            "action_mode" => (IDC_ACTION_MODE_KEY, strings::FIELD_ACTION_MODE),
            "pitswap" => (IDC_PITSWAP_KEY, strings::FIELD_PITSWAP),
            "history" => (IDC_HISTORY_KEY, strings::FIELD_HISTORY_KEY),
            _ => (IDC_ONE_TIME_STOP_KEY, strings::FIELD_ONE_TIME_STOP),
        };
        return Err(Invalid(id, strings::invalid_field(what, &e)));
    }
    Ok(s)
}

fn message(hwnd: HWND, text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    dlg::message(hwnd, text, strings::SETTINGS_TITLE, flags)
}

/// OK: check, confirm a limit that deletes clips, and close.
fn on_ok(hwnd: HWND, ctx: &mut Ctx) {
    let s = match read(hwnd, &ctx.initial) {
        Ok(s) => s,
        Err(Invalid(id, msg)) => {
            message(hwnd, &msg, MB_OK | MB_ICONWARNING);
            unsafe {
                if let Some(h) = dlg::item(hwnd, id) {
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
    if s.keep_days < ctx.initial.keep_days {
        let cutoff = history_cutoff(crate::worker::now_utc_ms(), s.keep_days);
        let gone = ctx.history.iter().filter(|&&t| t < cutoff).count();
        if gone > 0 {
            let r = message(hwnd, &strings::confirm_history_trim(gone, s.keep_days), MB_YESNO | MB_ICONQUESTION);
            if r != IDYES.0 {
                return;
            }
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
    use windows::core::PCWSTR;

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
            default_format: Some(Format::NumberedList),
            revert_format: true,
            cycle_formats: vec![Format::Uppercase],
            run_at_login: true,
            action_mode_key: None,
            pitswap_key: hotkey::Hotkey::parse("Ctrl+Alt+P").unwrap(),
            one_time_stop_key: hotkey::Hotkey::parse("Win+Shift+O").unwrap(),
            history_key: hotkey::Hotkey::parse("Ctrl+Alt+H").unwrap(),
            keep_days: 7,
            store_images: true,
            close_after_paste: false,
        };
        for s in [initial, Settings::default()] {
            let mut ctx =
                Ctx { hinst, initial: s.clone(), clips: 0, history: &[], choice: Choice::Cancel, icons: Vec::new() };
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
            }
            dlg::destroy_icons(&mut ctx.icons);
            OPEN.store(0, Ordering::Relaxed);
            assert_eq!(back, Ok(s));
        }
    }
}
