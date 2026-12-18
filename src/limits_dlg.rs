//! A channel's limits: how many clips it keeps and for how many days
//! (`model::Limits`). The Organizer's "Limits..." (Alt+Enter on a channel).
//! For channel 0 they are the `max_clips` and `max_age_days` settings.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, MB_ICONWARNING, MB_OK,
    SendMessageW, SetWindowLongPtrW, WM_COMMAND, WM_INITDIALOG,
};

use crate::dlg::{self, set_text, text};
use crate::model::Limits;
use crate::res::{self, IDC_LIM_CLIPS, IDC_LIM_DAYS, IDC_LIM_NOTE, IDC_LIM_PROMPT, IDD_LIMITS};
use crate::settings::{MAX_CLIPS_LIMIT, MAX_KEEP_DAYS};
use crate::{dlog, strings};

struct Ctx<'a> {
    hinst: HINSTANCE,
    prompt: &'a str,
    note: &'a str,
    limits: Limits,
    ok: bool,
    icons: Vec<HICON>,
}

/// Asks for new limits over `owner`. `prompt` names the channel. Returns
/// them, checked, or None if cancelled. Modal.
pub fn show(hinst: HINSTANCE, owner: Option<HWND>, prompt: &str, note: &str, current: Limits) -> Option<Limits> {
    let mut ctx = Ctx { hinst, prompt, note, limits: current, ok: false, icons: Vec::new() };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_LIMITS),
            owner,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("limits: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return None;
    }
    ctx.ok.then_some(ctx.limits)
}

/// The limits as the dialog shows them, or the field that is wrong and why.
fn read(hwnd: HWND) -> Result<Limits, (i32, String)> {
    let num = |id: i32, what: &str, hi: u32| {
        text(hwnd, id)
            .parse::<u32>()
            .ok()
            .filter(|v| *v <= hi)
            .ok_or_else(|| (id, strings::invalid_field(what, &format!("must be a whole number from 0 to {hi}"))))
    };
    Ok(Limits {
        max_clips: num(IDC_LIM_CLIPS, strings::FIELD_LIMIT_CLIPS, MAX_CLIPS_LIMIT)?,
        max_age_days: num(IDC_LIM_DAYS, strings::FIELD_LIMIT_DAYS, MAX_KEEP_DAYS)?,
    })
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
                let ctx = &mut *(lparam.0 as *mut Ctx);
                set_text(hwnd, IDC_LIM_PROMPT, ctx.prompt);
                set_text(hwnd, IDC_LIM_NOTE, ctx.note);
                set_text(hwnd, IDC_LIM_CLIPS, &ctx.limits.max_clips.to_string());
                set_text(hwnd, IDC_LIM_DAYS, &ctx.limits.max_age_days.to_string());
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
                        Ok(l) => {
                            ctx.limits = l;
                            ctx.ok = true;
                            let _ = EndDialog(hwnd, 1);
                        }
                        Err((id, msg)) => {
                            dlg::message(hwnd, &msg, strings::LIMITS_TITLE, MB_OK | MB_ICONWARNING);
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

    /// The template is embedded and its fields read back what was set.
    #[test]
    fn dialog_round_trip() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let l = Limits { max_clips: 25, max_age_days: 7 };
        let mut ctx = Ctx { hinst, prompt: "Channel 1 {work}", note: "", limits: l, ok: false, icons: Vec::new() };
        let hwnd = unsafe {
            CreateDialogParamW(
                Some(hinst),
                res::int_resource(IDD_LIMITS),
                None,
                Some(dlg_proc),
                LPARAM(&mut ctx as *mut Ctx as isize),
            )
        }
        .expect("the dialog template is embedded");
        let back = read(hwnd).map_err(|(_, m)| m);
        set_text(hwnd, IDC_LIM_DAYS, "36501");
        let bad = read(hwnd).map_err(|(id, _)| id);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        dlg::destroy_icons(&mut ctx.icons);
        assert_eq!(back, Ok(l));
        assert_eq!(bad, Err(IDC_LIM_DAYS));
    }
}
