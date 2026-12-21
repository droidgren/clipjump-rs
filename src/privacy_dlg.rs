//! The Privacy dialog, from the Settings dialog's "Privacy..." button:
//! `keep_session`, `skip_private`, `never_record`, `skip_card_numbers`, `sensitive_apps`,
//! `sensitive_titles`, `sensitive_browser_popups` and `sensitive_minutes`. Like "Programs to ignore...", it edits the Settings
//! dialog's copy; the values are checked with the settings file's rules.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, MB_ICONWARNING, MB_OK,
    SendMessageW, SetWindowLongPtrW, WM_COMMAND, WM_INITDIALOG,
};

use crate::dlg::{self, checked, raw_text, set_check, set_text, text};
use crate::res::{self, *};
use crate::settings::{self, MAX_SENSITIVE_MINUTES, Settings};
use crate::{dlog, strings};

/// The settings this dialog edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Privacy {
    pub keep_session: bool,
    pub skip_private: bool,
    pub never_record: Vec<String>,
    pub skip_card_numbers: bool,
    pub sensitive_apps: Vec<String>,
    pub sensitive_titles: Vec<String>,
    pub sensitive_browser_popups: bool,
    pub sensitive_minutes: u32,
}

impl Privacy {
    pub fn of(s: &Settings) -> Privacy {
        Privacy {
            keep_session: s.keep_session,
            skip_private: s.skip_private,
            never_record: s.never_record.clone(),
            skip_card_numbers: s.skip_card_numbers,
            sensitive_apps: s.sensitive_apps.clone(),
            sensitive_titles: s.sensitive_titles.clone(),
            sensitive_browser_popups: s.sensitive_browser_popups,
            sensitive_minutes: s.sensitive_minutes,
        }
    }

    /// Puts these values into `s`.
    pub fn apply(self, s: &mut Settings) {
        s.keep_session = self.keep_session;
        s.skip_private = self.skip_private;
        s.never_record = self.never_record;
        s.skip_card_numbers = self.skip_card_numbers;
        s.sensitive_apps = self.sensitive_apps;
        s.sensitive_titles = self.sensitive_titles;
        s.sensitive_browser_popups = self.sensitive_browser_popups;
        s.sensitive_minutes = self.sensitive_minutes;
    }

    /// The Settings dialog's line about them.
    pub fn summary(&self) -> String {
        strings::privacy_summary(
            self.keep_session,
            self.skip_private,
            self.never_record.len(),
            self.skip_card_numbers,
            self.sensitive_apps.len(),
            self.sensitive_titles.len(),
            self.sensitive_browser_popups,
        )
    }
}

struct Ctx {
    hinst: HINSTANCE,
    privacy: Privacy,
    ok: bool,
    icons: Vec<HICON>,
}

/// Shows the dialog over `owner`. Returns the new values, or None if
/// cancelled. Modal.
pub fn show(hinst: HINSTANCE, owner: Option<HWND>, current: &Privacy) -> Option<Privacy> {
    let mut ctx = Ctx { hinst, privacy: current.clone(), ok: false, icons: Vec::new() };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_PRIVACY),
            owner,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("privacy: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return None;
    }
    ctx.ok.then_some(ctx.privacy)
}

/// The patterns in a multi-line field: one per line, blank lines left out.
/// A pattern isn't trimmed (spaces can matter), only the line break. Err has
/// the 1-based line of the first wrong one and why.
pub fn parse_patterns(field: &str) -> Result<Vec<String>, (usize, String)> {
    let mut out = Vec::new();
    for (i, line) in field.split('\n').enumerate() {
        let p = line.strip_suffix('\r').unwrap_or(line);
        if p.trim().is_empty() {
            continue;
        }
        settings::check_pattern(p).map_err(|e| (i + 1, e))?;
        out.push(p.to_string());
    }
    Ok(out)
}

/// The exe names in a multi-line field: one per line, trimmed, blank lines
/// and repeats left out.
pub fn parse_apps(field: &str) -> Result<Vec<String>, (usize, String)> {
    let mut out: Vec<String> = Vec::new();
    for (i, line) in field.lines().enumerate() {
        let app = line.trim();
        if app.is_empty() {
            continue;
        }
        settings::check_app_name(app).map_err(|e| (i + 1, e))?;
        if !out.iter().any(|a| a.eq_ignore_ascii_case(app)) {
            out.push(app.to_string());
        }
    }
    Ok(out)
}

/// The window titles in a multi-line field: one per line, trimmed, blank
/// lines and repeats (case ignored) left out.
pub fn parse_titles(field: &str) -> Result<Vec<String>, (usize, String)> {
    let mut out: Vec<String> = Vec::new();
    for (i, line) in field.lines().enumerate() {
        let title = line.trim();
        if title.is_empty() {
            continue;
        }
        settings::check_title(title).map_err(|e| (i + 1, e))?;
        if !out.iter().any(|t| t.to_lowercase() == title.to_lowercase()) {
            out.push(title.to_string());
        }
    }
    Ok(out)
}

fn fill(hwnd: HWND, p: &Privacy) {
    set_check(hwnd, IDC_PRV_KEEP_SESSION, p.keep_session);
    set_check(hwnd, IDC_PRV_PRIVATE, p.skip_private);
    set_text(hwnd, IDC_PRV_PATTERNS, &p.never_record.join("\r\n"));
    set_check(hwnd, IDC_PRV_CARDS, p.skip_card_numbers);
    set_text(hwnd, IDC_PRV_SENSITIVE, &p.sensitive_apps.join("\r\n"));
    set_text(hwnd, IDC_PRV_SENSITIVE_TITLES, &p.sensitive_titles.join("\r\n"));
    set_check(hwnd, IDC_PRV_POPUPS, p.sensitive_browser_popups);
    set_text(hwnd, IDC_PRV_MINUTES, &p.sensitive_minutes.to_string());
}

/// The values as the dialog shows them, or the field that is wrong and why.
fn read(hwnd: HWND) -> Result<Privacy, (i32, String)> {
    let never_record = parse_patterns(&raw_text(hwnd, IDC_PRV_PATTERNS))
        .map_err(|(line, e)| (IDC_PRV_PATTERNS, strings::invalid_pattern(line, &e)))?;
    let sensitive_apps = parse_apps(&raw_text(hwnd, IDC_PRV_SENSITIVE))
        .map_err(|(line, e)| (IDC_PRV_SENSITIVE, strings::invalid_sensitive(line, &e)))?;
    let sensitive_titles = parse_titles(&raw_text(hwnd, IDC_PRV_SENSITIVE_TITLES))
        .map_err(|(line, e)| (IDC_PRV_SENSITIVE_TITLES, strings::invalid_sensitive_title(line, &e)))?;
    let sensitive_minutes = text(hwnd, IDC_PRV_MINUTES)
        .parse::<u32>()
        .ok()
        .filter(|m| (1..=MAX_SENSITIVE_MINUTES).contains(m))
        .ok_or_else(|| {
            let e = format!("must be a whole number from 1 to {MAX_SENSITIVE_MINUTES}");
            (IDC_PRV_MINUTES, strings::invalid_field(strings::FIELD_SENSITIVE_MINUTES, &e))
        })?;
    Ok(Privacy {
        keep_session: checked(hwnd, IDC_PRV_KEEP_SESSION),
        skip_private: checked(hwnd, IDC_PRV_PRIVATE),
        never_record,
        skip_card_numbers: checked(hwnd, IDC_PRV_CARDS),
        sensitive_apps,
        sensitive_titles,
        sensitive_browser_popups: checked(hwnd, IDC_PRV_POPUPS),
        sensitive_minutes,
    })
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
                let ctx = &mut *(lparam.0 as *mut Ctx);
                fill(hwnd, &ctx.privacy);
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
                        Ok(p) => {
                            ctx.privacy = p;
                            ctx.ok = true;
                            let _ = EndDialog(hwnd, 1);
                        }
                        Err((id, msg)) => {
                            dlg::message(hwnd, &msg, strings::PRIVACY_TITLE, MB_OK | MB_ICONWARNING);
                            if let Some(h) = dlg::item(hwnd, id) {
                                let _ = SetFocus(Some(h));
                                if id == IDC_PRV_MINUTES {
                                    SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                                }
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

    #[test]
    fn fields_are_parsed_and_checked() {
        assert_eq!(parse_patterns("^a\r\n\r\n  \r\n(?i)b c\r\n"), Ok(vec!["^a".to_string(), "(?i)b c".to_string()]));
        assert_eq!(parse_patterns("ok\r\n(").map_err(|(l, _)| l), Err(2));
        assert_eq!(parse_patterns(""), Ok(vec![]));
        assert_eq!(
            parse_apps(" KeePassXC.exe \r\nkeepassxc.EXE\r\n\r\nBitwarden.exe"),
            Ok(vec!["KeePassXC.exe".to_string(), "Bitwarden.exe".to_string()])
        );
        assert_eq!(parse_apps("a.exe\nKeePass").map_err(|(l, _)| l), Err(2));
        assert_eq!(
            parse_titles(" Bitwarden \r\nBITWARDEN\r\n\r\nVault | 1Password"),
            Ok(vec!["Bitwarden".to_string(), "Vault | 1Password".to_string()])
        );
        assert_eq!(parse_titles(""), Ok(vec![]));
    }

    /// The template is embedded and every field reads back what was set.
    #[test]
    fn dialog_round_trip() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        for p in [
            Privacy::of(&Settings::default()),
            Privacy {
                keep_session: false,
                skip_private: false,
                never_record: vec!["^secret".into(), "(?i)password: .+".into()],
                skip_card_numbers: true,
                sensitive_apps: vec!["KeePassXC.exe".into(), "1Password.exe".into()],
                sensitive_titles: vec!["Bitwarden".into(), "Vault | 1Password".into()],
                sensitive_browser_popups: true,
                sensitive_minutes: 12,
            },
        ] {
            let mut ctx = Ctx { hinst, privacy: p.clone(), ok: false, icons: Vec::new() };
            let hwnd = unsafe {
                CreateDialogParamW(
                    Some(hinst),
                    res::int_resource(IDD_PRIVACY),
                    None,
                    Some(dlg_proc),
                    LPARAM(&mut ctx as *mut Ctx as isize),
                )
            }
            .expect("the dialog template is embedded");
            let back = read(hwnd).map_err(|(_, m)| m);
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            dlg::destroy_icons(&mut ctx.icons);
            assert_eq!(back, Ok(p));
        }
    }
}
