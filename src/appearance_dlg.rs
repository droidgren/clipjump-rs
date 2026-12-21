//! The Appearance dialog, from the Settings dialog's "Appearance..." button:
//! the `[appearance]` section (`theme`, `preview_theme`, `preview_font_size`,
//! `preview_lines`, `preview_footer`). Like "Privacy...", it edits the Settings dialog's copy;
//! the values are checked with the settings file's rules.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, MB_ICONWARNING, MB_OK,
    SendMessageW, SetWindowLongPtrW, WM_COMMAND, WM_INITDIALOG,
};

use crate::dlg::{self, checked, combo_add, combo_select, combo_value, set_check, set_text, text};
use crate::popup::{MAX_FONT_PT, MIN_FONT_PT};
use crate::res::{self, *};
use crate::settings::{MAX_PREVIEW_LINES, Settings};
use crate::theme::Theme;
use crate::{dlog, strings};

/// The settings this dialog edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Appearance {
    pub theme: Theme,
    pub preview_theme: Option<Theme>,
    pub preview_font_size: u32,
    pub preview_lines: u32,
    pub preview_footer: bool,
}

impl Appearance {
    pub fn of(s: &Settings) -> Appearance {
        Appearance {
            theme: s.theme,
            preview_theme: s.preview_theme,
            preview_font_size: s.preview_font_size,
            preview_lines: s.preview_lines,
            preview_footer: s.preview_footer,
        }
    }

    /// Puts these values into `s`.
    pub fn apply(self, s: &mut Settings) {
        s.theme = self.theme;
        s.preview_theme = self.preview_theme;
        s.preview_font_size = self.preview_font_size;
        s.preview_lines = self.preview_lines;
        s.preview_footer = self.preview_footer;
    }
}

struct Ctx {
    hinst: HINSTANCE,
    appearance: Appearance,
    ok: bool,
    icons: Vec<HICON>,
}

/// Shows the dialog over `owner`. Returns the new values, or None if
/// cancelled. Modal.
pub fn show(hinst: HINSTANCE, owner: Option<HWND>, current: Appearance) -> Option<Appearance> {
    let mut ctx = Ctx { hinst, appearance: current, ok: false, icons: Vec::new() };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_APPEARANCE),
            owner,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("appearance: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return None;
    }
    ctx.ok.then_some(ctx.appearance)
}

fn theme_label(t: Theme) -> &'static str {
    match t {
        Theme::System => strings::THEME_SYSTEM,
        Theme::Light => strings::THEME_LIGHT,
        Theme::Dark => strings::THEME_DARK,
    }
}

fn fill(hwnd: HWND, a: &Appearance) {
    for (i, t) in Theme::ALL.into_iter().enumerate() {
        combo_add(hwnd, IDC_APP_THEME, theme_label(t), i);
        if t == a.theme {
            combo_select(hwnd, IDC_APP_THEME, i);
        }
    }
    // Item data: 0 = "same", else 1 + the index in Theme::ALL.
    let i = combo_add(hwnd, IDC_APP_PREVIEW_THEME, strings::PREVIEW_THEME_SAME, 0);
    combo_select(hwnd, IDC_APP_PREVIEW_THEME, i);
    for (n, t) in Theme::ALL.into_iter().enumerate() {
        let i = combo_add(hwnd, IDC_APP_PREVIEW_THEME, theme_label(t), n + 1);
        if a.preview_theme == Some(t) {
            combo_select(hwnd, IDC_APP_PREVIEW_THEME, i);
        }
    }
    set_text(hwnd, IDC_APP_FONT, &a.preview_font_size.to_string());
    set_text(hwnd, IDC_APP_LINES, &a.preview_lines.to_string());
    set_check(hwnd, IDC_APP_FOOTER, a.preview_footer);
}

/// The values as the dialog shows them, or the field that is wrong and why.
fn read(hwnd: HWND) -> Result<Appearance, (i32, String)> {
    let theme = combo_value(hwnd, IDC_APP_THEME).and_then(|i| Theme::ALL.get(i).copied()).unwrap_or_default();
    let preview_theme = combo_value(hwnd, IDC_APP_PREVIEW_THEME)
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| Theme::ALL.get(i).copied());
    let preview_font_size = text(hwnd, IDC_APP_FONT)
        .parse::<u32>()
        .ok()
        .filter(|&v| v == 0 || (MIN_FONT_PT..=MAX_FONT_PT).contains(&v))
        .ok_or_else(|| {
            let e = format!("must be 0 (Windows' size) or a size in points from {MIN_FONT_PT} to {MAX_FONT_PT}");
            (IDC_APP_FONT, strings::invalid_field(strings::FIELD_PREVIEW_FONT, &e))
        })?;
    let preview_lines =
        text(hwnd, IDC_APP_LINES).parse::<u32>().ok().filter(|v| (1..=MAX_PREVIEW_LINES).contains(v)).ok_or_else(
            || {
                let e = format!("must be a whole number from 1 to {MAX_PREVIEW_LINES}");
                (IDC_APP_LINES, strings::invalid_field(strings::FIELD_PREVIEW_LINES, &e))
            },
        )?;
    Ok(Appearance {
        theme,
        preview_theme,
        preview_font_size,
        preview_lines,
        preview_footer: checked(hwnd, IDC_APP_FOOTER),
    })
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
                let ctx = &mut *(lparam.0 as *mut Ctx);
                fill(hwnd, &ctx.appearance);
                ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
                1
            }
            WM_COMMAND => {
                let ctx = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ctx;
                if ctx.is_null() {
                    return 0;
                }
                let ctx = &mut *ctx;
                match (wparam.0 & 0xFFFF) as i32 {
                    id if id == IDOK.0 => match read(hwnd) {
                        Ok(a) => {
                            ctx.appearance = a;
                            ctx.ok = true;
                            let _ = EndDialog(hwnd, 1);
                        }
                        Err((id, msg)) => {
                            dlg::message(hwnd, &msg, strings::APPEARANCE_TITLE, MB_OK | MB_ICONWARNING);
                            if let Some(h) = dlg::item(hwnd, id) {
                                let _ = SetFocus(Some(h));
                                SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                            }
                        }
                    },
                    id if id == IDCANCEL.0 => {
                        let _ = EndDialog(hwnd, 1);
                    }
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

    /// The template is embedded and every field reads back what was set.
    #[test]
    fn dialog_round_trip() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        for a in [
            Appearance::of(&Settings::default()),
            Appearance {
                theme: Theme::Dark,
                preview_theme: None,
                preview_font_size: 14,
                preview_lines: 3,
                preview_footer: false,
            },
            Appearance {
                theme: Theme::Light,
                preview_theme: Some(Theme::Dark),
                preview_font_size: 36,
                preview_lines: 40,
                preview_footer: true,
            },
            Appearance {
                theme: Theme::Dark,
                preview_theme: Some(Theme::System),
                preview_font_size: 0,
                preview_lines: 1,
                preview_footer: true,
            },
        ] {
            let mut ctx = Ctx { hinst, appearance: a, ok: false, icons: Vec::new() };
            let hwnd = unsafe {
                CreateDialogParamW(
                    Some(hinst),
                    res::int_resource(IDD_APPEARANCE),
                    None,
                    Some(dlg_proc),
                    LPARAM(&mut ctx as *mut Ctx as isize),
                )
            }
            .expect("the dialog template is embedded");
            let back = read(hwnd).map_err(|(_, m)| m);
            set_text(hwnd, IDC_APP_FONT, "5");
            let small = read(hwnd).map_err(|(id, _)| id);
            set_text(hwnd, IDC_APP_FONT, "0");
            set_text(hwnd, IDC_APP_LINES, "0");
            let no_lines = read(hwnd).map_err(|(id, _)| id);
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            dlg::destroy_icons(&mut ctx.icons);
            assert_eq!(back, Ok(a));
            assert_eq!(small, Err(IDC_APP_FONT));
            assert_eq!(no_lines, Err(IDC_APP_LINES));
        }
    }
}
