//! The channel chooser (PLAN.md §1.2): where Move and Copy in paste mode send
//! a clip. A list of the channels, and "a new channel" last.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, SendDlgItemMessageW,
    SetWindowLongPtrW, SetWindowTextW, WM_COMMAND, WM_INITDIALOG,
};
use windows::core::PCWSTR;

use crate::dlg::{self, set_text};
use crate::res::{self, IDC_CH_LIST, IDC_CH_PROMPT, IDD_CHANNEL};
use crate::wide::to_wide;
use crate::{dlog, foreground};

const LB_ADDSTRING: u32 = 0x0180;
const LB_SETCURSEL: u32 = 0x0186;
const LB_GETCURSEL: u32 = 0x0188;
const LBN_DBLCLK: u32 = 2;

struct Ctx<'a> {
    hinst: HINSTANCE,
    title: &'a str,
    prompt: &'a str,
    items: &'a [String],
    selected: Option<usize>,
    icons: Vec<HICON>,
}

/// Shows `items` under `prompt`, with `select` selected. Returns the index of
/// the item chosen, or None if cancelled. Modal: don't hold app state
/// borrowed across it.
pub fn show(hinst: HINSTANCE, title: &str, prompt: &str, items: &[String], select: usize) -> Option<usize> {
    let mut ctx = Ctx { hinst, title, prompt, items, selected: Some(select), icons: Vec::new() };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_CHANNEL),
            None,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("channel dialog: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return None;
    }
    if r == 1 { ctx.selected } else { None }
}

fn current(hwnd: HWND) -> Option<usize> {
    let i = unsafe { SendDlgItemMessageW(hwnd, IDC_CH_LIST, LB_GETCURSEL, WPARAM(0), LPARAM(0)) }.0;
    usize::try_from(i).ok()
}

fn init(hwnd: HWND, ctx: &mut Ctx) {
    let title = to_wide(ctx.title);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(title.as_ptr()));
    }
    set_text(hwnd, IDC_CH_PROMPT, ctx.prompt);
    for item in ctx.items {
        let w = to_wide(item);
        unsafe {
            SendDlgItemMessageW(hwnd, IDC_CH_LIST, LB_ADDSTRING, WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
    }
    if let Some(i) = ctx.selected {
        unsafe {
            SendDlgItemMessageW(hwnd, IDC_CH_LIST, LB_SETCURSEL, WPARAM(i), LPARAM(0));
        }
    }
    ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
    // Opened from paste mode, while another program is in front.
    dlg::to_front(hwnd);
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
                init(hwnd, &mut *(lparam.0 as *mut Ctx));
                // The list has the focus, so arrow keys choose at once.
                if let Some(list) = dlg::item(hwnd, IDC_CH_LIST) {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(list));
                }
                0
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
                let id = (wparam.0 & 0xFFFF) as i32;
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                match id {
                    _ if id == IDOK.0 || (id == IDC_CH_LIST && code == LBN_DBLCLK) => {
                        ctx.selected = current(hwnd);
                        if ctx.selected.is_some() {
                            let _ = EndDialog(hwnd, 1);
                        }
                    }
                    _ if id == IDCANCEL.0 => {
                        let _ = EndDialog(hwnd, 2);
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

    /// The template is embedded and the list is filled and selected.
    #[test]
    fn dialog_lists_the_channels() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let items = vec!["0 - Default".to_string(), "1 - pit".to_string(), "2 - (a new channel)".to_string()];
        let mut ctx = Ctx { hinst, title: "t", prompt: "p", items: &items, selected: Some(1), icons: Vec::new() };
        let hwnd = unsafe {
            CreateDialogParamW(
                Some(hinst),
                res::int_resource(IDD_CHANNEL),
                None,
                Some(dlg_proc),
                LPARAM(&mut ctx as *mut Ctx as isize),
            )
        }
        .expect("the dialog template is embedded");
        let count = unsafe {
            SendDlgItemMessageW(hwnd, IDC_CH_LIST, 0x018B /* LB_GETCOUNT */, WPARAM(0), LPARAM(0))
        }
        .0;
        let sel = current(hwnd);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        dlg::destroy_icons(&mut ctx.icons);
        assert_eq!((count, sel), (3, Some(1)));
    }
}
