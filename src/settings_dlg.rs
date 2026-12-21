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

use crate::appearance_dlg::{self, Appearance};
use crate::dlg::{self, checked, combo_add, combo_select, combo_value, set_check, set_text, text};
use crate::formats::Format;
use crate::hotkey::{self, Trigger};
use crate::model::{ClipMeta, Limits, history_cutoff, over_limits};
use crate::privacy_dlg::{self, Privacy};
use crate::res::{self, *};
use crate::settings::{self, Anchor, MAX_CLIPS_LIMIT, MAX_COORD, MAX_DELAY_MS, MAX_KEEP_DAYS, Settings};
use crate::{cycle_dlg, dlog, ignore_dlg, strings};

/// How the dialog was closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Cancel,
    Save(Box<Settings>),
}

struct Ctx<'a> {
    hinst: HINSTANCE,
    initial: Settings,
    /// Channel 0's clips now, to warn before new limits delete some.
    clips: &'a [ClipMeta],
    /// When each history entry was copied, to warn before fewer days delete
    /// some.
    history: &'a [i64],
    /// The ignore list as the dialog has it: programs, window classes.
    ignore: ignore_dlg::Lists,
    /// The formats Z steps through, as the dialog has them.
    cycle: Vec<Format>,
    /// The Privacy dialog's settings, as the dialog has them.
    privacy: Privacy,
    /// The Appearance dialog's settings, as the dialog has them.
    appearance: Appearance,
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
pub fn show(hinst: HINSTANCE, current: &Settings, clips: &[ClipMeta], history: &[i64]) -> Choice {
    let mut ctx = Ctx {
        hinst,
        initial: current.clone(),
        clips,
        history,
        ignore: (current.ignore_apps.clone(), current.ignore_classes.clone()),
        cycle: current.cycle_formats.clone(),
        privacy: Privacy::of(current),
        appearance: Appearance::of(current),
        choice: Choice::Cancel,
        icons: Vec::new(),
    };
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
    set_text(hwnd, IDC_MAX_AGE, &s.max_age_days.to_string());
    set_text(hwnd, IDC_PRIVACY_SUMMARY, &ctx.privacy.summary());
    set_check(hwnd, IDC_STORE_DUPLICATES, s.store_duplicates);
    set_check(hwnd, IDC_COPY_TOAST, s.copy_toast);
    set_check(hwnd, IDC_COPY_BEEP, s.copy_beep);
    set_check(hwnd, IDC_WIN_SHORTCUTS, s.win_shortcuts);
    show_ignore(hwnd, &ctx.ignore);
    show_cycle(hwnd, &ctx.cycle);
    set_text(hwnd, IDC_TEXT_EDITOR, &s.text_editor);
    set_text(hwnd, IDC_IMAGE_EDITOR, &s.image_editor);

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
    set_text(hwnd, IDC_QUICK_PASTE, &hotkey::modifiers_text(s.quick_paste));
    // Item data: 0 = the active channel, else 1 + the channel number.
    let i = combo_add(hwnd, IDC_QUICK_PASTE_CHANNEL, strings::QUICK_PASTE_ACTIVE, 0);
    combo_select(hwnd, IDC_QUICK_PASTE_CHANNEL, i);
    let mut channels: Vec<u32> = (0..10).collect();
    channels.extend(s.quick_paste_channel.filter(|&c| c >= 10));
    for c in channels {
        let i = combo_add(hwnd, IDC_QUICK_PASTE_CHANNEL, &strings::quick_paste_channel(c), c as usize + 1);
        if s.quick_paste_channel == Some(c) {
            combo_select(hwnd, IDC_QUICK_PASTE_CHANNEL, i);
        }
    }
    update_fixed(hwnd);

    ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

fn show_ignore(hwnd: HWND, (apps, classes): &ignore_dlg::Lists) {
    set_text(hwnd, IDC_IGNORE_SUMMARY, &strings::ignore_summary(apps.len(), classes.len()));
}

/// "Programs to ignore...": the ignore list, on top of this dialog.
fn edit_ignore(hwnd: HWND, ctx: &mut Ctx) {
    if let Some(lists) = ignore_dlg::show(ctx.hinst, Some(hwnd), &ctx.ignore) {
        ctx.ignore = lists;
        show_ignore(hwnd, &ctx.ignore);
    }
}

/// "Appearance...": the Appearance dialog, on top of this dialog.
fn edit_appearance(hwnd: HWND, ctx: &mut Ctx) {
    if let Some(a) = appearance_dlg::show(ctx.hinst, Some(hwnd), ctx.appearance) {
        ctx.appearance = a;
    }
}

/// "Privacy...": the Privacy dialog, on top of this dialog.
fn edit_privacy(hwnd: HWND, ctx: &mut Ctx) {
    if let Some(p) = privacy_dlg::show(ctx.hinst, Some(hwnd), &ctx.privacy) {
        ctx.privacy = p;
        set_text(hwnd, IDC_PRIVACY_SUMMARY, &ctx.privacy.summary());
    }
}

fn show_cycle(hwnd: HWND, cycle: &[Format]) {
    let names: Vec<&str> = cycle.iter().map(|f| f.name()).collect();
    set_text(hwnd, IDC_CYCLE_SUMMARY, &strings::cycle_summary(&names));
}

/// "Formats for Z...": the formats Z steps through, on top of this dialog.
fn edit_cycle(hwnd: HWND, ctx: &mut Ctx) {
    if let Some(cycle) = cycle_dlg::show(ctx.hinst, Some(hwnd), &ctx.cycle) {
        ctx.cycle = cycle;
        show_cycle(hwnd, &ctx.cycle);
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
fn hotkey_fields(s: &Settings) -> [(i32, Option<hotkey::Hotkey>); 11] {
    let keys = settings::hotkeys(s);
    std::array::from_fn(|i| (hotkey_control(keys[i].0).0, keys[i].1))
}

/// The edit of a hotkey, by its name in `settings::hotkeys`, and what the
/// messages call it.
fn hotkey_control(name: &str) -> (i32, &'static str) {
    match name {
        "action_mode" => (IDC_ACTION_MODE_KEY, strings::FIELD_ACTION_MODE),
        "pitswap" => (IDC_PITSWAP_KEY, strings::FIELD_PITSWAP),
        "history" => (IDC_HISTORY_KEY, strings::FIELD_HISTORY_KEY),
        "organizer" => (IDC_ORGANIZER_KEY, strings::FIELD_ORGANIZER_KEY),
        "hold_clip" => (IDC_HOLD_CLIP_KEY, strings::FIELD_HOLD_CLIP_KEY),
        "copy_file_path" => (IDC_COPY_FILE_PATH_KEY, strings::FIELD_COPY_FILE_PATH_KEY),
        "copy_folder_path" => (IDC_COPY_FOLDER_PATH_KEY, strings::FIELD_COPY_FOLDER_PATH_KEY),
        "copy_file_data" => (IDC_COPY_FILE_DATA_KEY, strings::FIELD_COPY_FILE_DATA_KEY),
        "disable" => (IDC_DISABLE_KEY, strings::FIELD_DISABLE_KEY),
        "incognito" => (IDC_INCOGNITO_KEY, strings::FIELD_INCOGNITO_KEY),
        "quick_paste" => (IDC_QUICK_PASTE, strings::FIELD_QUICK_PASTE),
        _ => (IDC_ONE_TIME_STOP_KEY, strings::FIELD_ONE_TIME_STOP),
    }
}

fn hotkey_field(hwnd: HWND, name: &str) -> Result<Option<hotkey::Hotkey>, Invalid> {
    let (id, what) = hotkey_control(name);
    settings::check_hotkey(&text(hwnd, id)).map_err(|e| Invalid(id, strings::invalid_field(what, &e)))
}

fn program_field(hwnd: HWND, id: i32, what: &str) -> Result<String, Invalid> {
    settings::check_program(&text(hwnd, id)).map_err(|e| Invalid(id, strings::invalid_field(what, &e)))
}

/// The settings as the dialog shows them, checked.
fn read(hwnd: HWND, ctx: &Ctx) -> Result<Settings, Invalid> {
    let (initial, ignore) = (&ctx.initial, &ctx.ignore);
    let max_clips = number(hwnd, IDC_MAX_CLIPS, strings::FIELD_MAX_CLIPS, 0, MAX_CLIPS_LIMIT as i64)? as u32;
    let max_age_days = number(hwnd, IDC_MAX_AGE, strings::FIELD_MAX_AGE, 0, MAX_KEEP_DAYS as i64)? as u32;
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
    let action_mode_key = hotkey_field(hwnd, "action_mode")?;
    let pitswap_key = hotkey_field(hwnd, "pitswap")?;
    let one_time_stop_key = hotkey_field(hwnd, "one_time_stop")?;
    let history_key = hotkey_field(hwnd, "history")?;
    let organizer_key = hotkey_field(hwnd, "organizer")?;
    let hold_clip_key = hotkey_field(hwnd, "hold_clip")?;
    let copy_file_path_key = hotkey_field(hwnd, "copy_file_path")?;
    let copy_folder_path_key = hotkey_field(hwnd, "copy_folder_path")?;
    let copy_file_data_key = hotkey_field(hwnd, "copy_file_data")?;
    let disable_key = hotkey_field(hwnd, "disable")?;
    let incognito_key = hotkey_field(hwnd, "incognito")?;
    let quick_paste = hotkey::Modifiers::parse(&text(hwnd, IDC_QUICK_PASTE))
        .map_err(|e| Invalid(IDC_QUICK_PASTE, strings::invalid_field(strings::FIELD_QUICK_PASTE, &e)))?;
    let quick_paste_channel =
        combo_value(hwnd, IDC_QUICK_PASTE_CHANNEL).and_then(|d| d.checked_sub(1)).map(|c| c as u32);
    let text_editor = program_field(hwnd, IDC_TEXT_EDITOR, strings::FIELD_TEXT_EDITOR)?;
    let image_editor = program_field(hwnd, IDC_IMAGE_EDITOR, strings::FIELD_IMAGE_EDITOR)?;
    let keep_days = number(hwnd, IDC_KEEP_DAYS, strings::FIELD_KEEP_DAYS, 0, MAX_KEEP_DAYS as i64)? as u32;
    let mut s = Settings {
        max_clips,
        max_age_days,
        store_duplicates: checked(hwnd, IDC_STORE_DUPLICATES),
        copy_toast: checked(hwnd, IDC_COPY_TOAST),
        copy_beep: checked(hwnd, IDC_COPY_BEEP),
        ignore_apps: ignore.0.clone(),
        ignore_classes: ignore.1.clone(),
        win_shortcuts: checked(hwnd, IDC_WIN_SHORTCUTS),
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
        cycle_formats: ctx.cycle.clone(),
        run_at_login: checked(hwnd, IDC_RUN_AT_LOGIN),
        action_mode_key,
        pitswap_key,
        one_time_stop_key,
        history_key,
        organizer_key,
        hold_clip_key,
        copy_file_path_key,
        copy_folder_path_key,
        copy_file_data_key,
        disable_key,
        incognito_key,
        quick_paste,
        quick_paste_channel,
        keep_days,
        store_images: checked(hwnd, IDC_STORE_IMAGES),
        close_after_paste: checked(hwnd, IDC_CLOSE_AFTER_PASTE),
        text_editor,
        image_editor,
        ..initial.clone()
    };
    ctx.privacy.clone().apply(&mut s);
    ctx.appearance.apply(&mut s);
    if let Some((name, e)) = settings::hotkey_clash(&s) {
        let (id, what) = hotkey_control(name);
        return Err(Invalid(id, strings::invalid_field(what, &e)));
    }
    Ok(s)
}

fn message(hwnd: HWND, text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    dlg::message(hwnd, text, strings::SETTINGS_TITLE, flags)
}

/// OK: check, confirm a limit that deletes clips, and close.
fn on_ok(hwnd: HWND, ctx: &mut Ctx) {
    let s = match read(hwnd, ctx) {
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
    let limits = |s: &Settings| Limits { max_clips: s.max_clips, max_age_days: s.max_age_days };
    if limits(&s) != limits(&ctx.initial) {
        let gone = over_limits(ctx.clips, limits(&s), crate::worker::now_utc_ms());
        if gone > 0 {
            let text = strings::confirm_limits(gone, ctx.clips.len(), strings::THEN_SAVE_SETTINGS);
            if message(hwnd, &text, MB_YESNO | MB_ICONQUESTION) != IDYES.0 {
                return;
            }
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
    ctx.choice = Choice::Save(Box::new(s));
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
                    IDC_ANCHOR if code == CBN_SELCHANGE => update_fixed(hwnd),
                    IDC_IGNORE_LIST => edit_ignore(hwnd, ctx),
                    IDC_CYCLE_FORMATS => edit_cycle(hwnd, ctx),
                    IDC_PRIVACY => edit_privacy(hwnd, ctx),
                    IDC_APPEARANCE => edit_appearance(hwnd, ctx),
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
            max_age_days: 9,
            keep_session: false,
            skip_private: false,
            never_record: vec!["^x".into()],
            skip_card_numbers: true,
            sensitive_apps: vec!["KeePassXC.exe".into()],
            sensitive_titles: vec!["Bitwarden".into()],
            sensitive_browser_popups: true,
            sensitive_minutes: 3,
            store_duplicates: true,
            copy_toast: false,
            copy_beep: true,
            ignore_apps: vec!["KeePass.exe".into(), "Other.EXE".into()],
            ignore_classes: vec!["Notepad".into()],
            win_shortcuts: true,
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
            organizer_key: hotkey::Hotkey::parse("Ctrl+Alt+O").unwrap(),
            hold_clip_key: hotkey::Hotkey::parse("Ctrl+Alt+B").unwrap(),
            copy_file_path_key: hotkey::Hotkey::parse("Ctrl+Alt+1").unwrap(),
            copy_folder_path_key: hotkey::Hotkey::parse("Ctrl+Alt+2").unwrap(),
            copy_file_data_key: hotkey::Hotkey::parse("Ctrl+Alt+3").unwrap(),
            disable_key: hotkey::Hotkey::parse("Ctrl+Alt+D").unwrap(),
            incognito_key: hotkey::Hotkey::parse("Ctrl+Alt+I").unwrap(),
            quick_paste: hotkey::Modifiers::parse("Alt+Shift").unwrap(),
            quick_paste_channel: Some(12),
            keep_days: 7,
            store_images: true,
            close_after_paste: false,
            text_editor: r"C:\Tools\Notepad++\notepad++.exe".into(),
            image_editor: "mspaint.exe".into(),
            theme: crate::theme::Theme::Dark,
            preview_theme: Some(crate::theme::Theme::Light),
            preview_font_size: 14,
            preview_lines: 5,
            preview_footer: false,
        };
        for s in [initial, Settings::default()] {
            let mut ctx = Ctx {
                hinst,
                initial: s.clone(),
                clips: &[],
                history: &[],
                ignore: (s.ignore_apps.clone(), s.ignore_classes.clone()),
                cycle: s.cycle_formats.clone(),
                privacy: Privacy::of(&s),
                appearance: Appearance::of(&s),
                choice: Choice::Cancel,
                icons: Vec::new(),
            };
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
            let back = read(hwnd, &ctx).map_err(|Invalid(id, m)| format!("{id}: {m}"));
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            dlg::destroy_icons(&mut ctx.icons);
            OPEN.store(0, Ordering::Relaxed);
            assert_eq!(back, Ok(s));
        }
    }
}
