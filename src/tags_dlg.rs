//! The Tags dialog (T in paste mode, PLAN.md §1.2): one line of
//! space-separated tags for a clip.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, SendDlgItemMessageW,
    SetWindowLongPtrW, WM_COMMAND, WM_INITDIALOG,
};

use crate::dlg::{self, set_text};
use crate::res::{self, IDC_TAGS, IDC_TAGS_PROMPT, IDD_TAGS};
use crate::{dlog, foreground, strings};

struct Ctx<'a> {
    hinst: HINSTANCE,
    prompt: &'a str,
    tags: String,
    ok: bool,
    icons: Vec<HICON>,
}

/// Tags as stored: words separated by single spaces.
pub fn normalize(tags: &str) -> String {
    tags.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Asks for the tags of a clip; `header` names it ("{Default} Clip 3").
/// Returns the new tags, or None if cancelled. Modal: don't hold app state
/// borrowed across it.
pub fn show(hinst: HINSTANCE, header: &str, tags: &str) -> Option<String> {
    let prompt = strings::tags_prompt(header);
    let mut ctx = Ctx { hinst, prompt: &prompt, tags: tags.to_string(), ok: false, icons: Vec::new() };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_TAGS),
            None,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("tags dialog: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return None;
    }
    ctx.ok.then(|| normalize(&ctx.tags))
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
                let ctx = &mut *(lparam.0 as *mut Ctx);
                set_text(hwnd, IDC_TAGS_PROMPT, ctx.prompt);
                set_text(hwnd, IDC_TAGS, &ctx.tags);
                SendDlgItemMessageW(hwnd, IDC_TAGS, EM_SETSEL, WPARAM(0), LPARAM(-1));
                ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
                // Opened from paste mode, while another program is in front.
                dlg::to_front(hwnd);
                1
            }
            dlg::WM_DLG_FRONT => {
                foreground::bring_to_front(hwnd);
                1
            }
            WM_COMMAND => {
                let ctx = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ctx;
                if ctx.is_null() {
                    return 0;
                }
                let ctx = &mut *ctx;
                match (wparam.0 & 0xFFFF) as i32 {
                    id if id == IDOK.0 => {
                        ctx.tags = dlg::raw_text(hwnd, IDC_TAGS);
                        ctx.ok = true;
                        let _ = EndDialog(hwnd, 1);
                    }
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

    #[test]
    fn tags_are_normalized() {
        assert_eq!(normalize("  work\turgent \r\n later "), "work urgent later");
        assert_eq!(normalize("   "), "");
    }
}
