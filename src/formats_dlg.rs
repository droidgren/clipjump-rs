//! The Common Formats window (PLAN.md §1.7): opens when a text clip is
//! pasted with the "common" format. It lists every format, shows the text as
//! it will be pasted, and lets you edit it before pasting. Regex replace
//! takes its search and replacement here. "Apply" makes the result the input
//! of the next format, so formats can be chained.
//!
//! The window remembers the last format and search text while the app runs.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, SendDlgItemMessageW,
    SetWindowLongPtrW, WM_COMMAND, WM_INITDIALOG,
};

use crate::dlg::{self, set_text};
use crate::formats::{self, Format};
use crate::res::{self, *};
use crate::wide::to_wide;
use crate::{dlog, foreground, strings};

const LB_ADDSTRING: u32 = 0x0180;
const LB_SETCURSEL: u32 = 0x0186;
const LB_GETCURSEL: u32 = 0x0188;
const LBN_SELCHANGE: u32 = 1;
const LBN_DBLCLK: u32 = 2;
const EN_CHANGE: u32 = 0x0300;
/// `EM_SETLIMITTEXT`: 0 lifts the 32K limit of an edit control.
const EM_SETLIMITTEXT: u32 = 0x00C5;

/// What the window remembers between uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memory {
    pub format: Option<Format>,
    pub search: String,
    pub replace: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Paste nothing.
    Cancel,
    /// "None" and the text not edited: paste the clip as it was copied, with
    /// its formatting.
    Original,
    /// Paste this plain text.
    Text(String),
}

/// The list: "None", then every format except Common Formats itself.
fn entries() -> Vec<Option<Format>> {
    std::iter::once(None).chain(Format::ALL.into_iter().filter(|&f| f != Format::Common).map(Some)).collect()
}

struct Ctx<'a> {
    hinst: HINSTANCE,
    /// The clip's text, with CRLF line breaks.
    original: String,
    /// What the selected format applies to: the original, or the result of Apply.
    input: String,
    memory: &'a mut Memory,
    choice: Choice,
    /// Set while the dialog fills its own fields, whose change
    /// notifications would otherwise recompute the result early.
    filling: bool,
    icons: Vec<HICON>,
}

/// Shows the window for `text`. Modal: don't hold app state borrowed across it.
pub fn show(hinst: HINSTANCE, text: &str, memory: &mut Memory) -> Choice {
    let original = formats::crlf(text);
    let mut ctx = Ctx {
        hinst,
        input: original.clone(),
        original,
        memory,
        choice: Choice::Cancel,
        filling: true,
        icons: Vec::new(),
    };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_FORMATS),
            None,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("formats dialog: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return Choice::Cancel;
    }
    ctx.choice
}

fn selected(hwnd: HWND) -> Option<Format> {
    let i = unsafe { SendDlgItemMessageW(hwnd, IDC_FMT_LIST, LB_GETCURSEL, WPARAM(0), LPARAM(0)) }.0;
    usize::try_from(i).ok().and_then(|i| entries().get(i).copied()).flatten()
}

fn select(hwnd: HWND, f: Option<Format>) {
    let i = entries().iter().position(|&e| e == f).unwrap_or(0);
    unsafe {
        SendDlgItemMessageW(hwnd, IDC_FMT_LIST, LB_SETCURSEL, WPARAM(i), LPARAM(0));
    }
}

/// Shows the selected format's result and description.
fn update(hwnd: HWND, ctx: &mut Ctx) {
    let f = selected(hwnd);
    let regex = f == Some(Format::RegexReplace);
    for id in [IDC_FMT_SEARCH, IDC_FMT_SEARCH_LABEL, IDC_FMT_REPLACE, IDC_FMT_REPLACE_LABEL] {
        dlg::enable(hwnd, id, regex);
    }
    let m = &ctx.memory;
    let out = f.map_or_else(|| ctx.input.clone(), |f| f.apply(&ctx.input, &m.search, &m.replace));
    let mut about = f.map_or(strings::FORMAT_NONE_ABOUT, Format::about).to_string();
    if regex && let Err(e) = formats::check_regex(&m.search) {
        about = strings::regex_error(&e);
    }
    ctx.filling = true;
    set_text(hwnd, IDC_FMT_TEXT, &formats::crlf(&out));
    set_text(hwnd, IDC_FMT_ABOUT, &about);
    ctx.filling = false;
}

fn init(hwnd: HWND, ctx: &mut Ctx) {
    unsafe {
        SendDlgItemMessageW(hwnd, IDC_FMT_TEXT, EM_SETLIMITTEXT, WPARAM(0), LPARAM(0));
    }
    for e in entries() {
        let w = to_wide(e.map_or(strings::FORMAT_NONE, Format::name));
        unsafe {
            SendDlgItemMessageW(hwnd, IDC_FMT_LIST, LB_ADDSTRING, WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
    }
    select(hwnd, ctx.memory.format);
    set_text(hwnd, IDC_FMT_SEARCH, &ctx.memory.search);
    set_text(hwnd, IDC_FMT_REPLACE, &ctx.memory.replace);
    update(hwnd, ctx);
    ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
    // Opened when Ctrl was released over another program.
    dlg::to_front(hwnd);
}

fn on_command(hwnd: HWND, ctx: &mut Ctx, id: i32, code: u32) -> bool {
    match id {
        IDC_FMT_LIST if code == LBN_SELCHANGE => update(hwnd, ctx),
        IDC_FMT_LIST if code == LBN_DBLCLK => finish(hwnd, ctx),
        IDC_FMT_SEARCH | IDC_FMT_REPLACE if code == EN_CHANGE => {
            if !ctx.filling {
                ctx.memory.search = dlg::raw_text(hwnd, IDC_FMT_SEARCH);
                ctx.memory.replace = dlg::raw_text(hwnd, IDC_FMT_REPLACE);
                update(hwnd, ctx);
            }
        }
        IDC_FMT_APPLY => {
            ctx.input = dlg::raw_text(hwnd, IDC_FMT_TEXT);
            select(hwnd, None);
            update(hwnd, ctx);
        }
        _ if id == IDOK.0 => finish(hwnd, ctx),
        _ if id == IDCANCEL.0 => unsafe {
            let _ = EndDialog(hwnd, 1);
        },
        _ => return false,
    }
    true
}

/// Paste: what to paste, and what to remember.
fn finish(hwnd: HWND, ctx: &mut Ctx) {
    let f = selected(hwnd);
    let text = dlg::raw_text(hwnd, IDC_FMT_TEXT);
    ctx.memory.format = f;
    ctx.choice = if f.is_none() && text == ctx.original { Choice::Original } else { Choice::Text(text) };
    unsafe {
        let _ = EndDialog(hwnd, 1);
    }
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
                init(hwnd, &mut *(lparam.0 as *mut Ctx));
                // Focus goes to the first control, the list.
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
                on_command(hwnd, &mut *ctx, (wparam.0 & 0xFFFF) as i32, ((wparam.0 >> 16) & 0xFFFF) as u32) as isize
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{CreateDialogParamW, DestroyWindow, SendMessageW};
    use windows::core::PCWSTR;

    /// Creates the window from the embedded template (hidden), picks formats
    /// and checks the text it would paste.
    #[test]
    fn dialog_applies_formats_and_chains_them() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let mut memory = Memory { format: Some(Format::Uppercase), ..Memory::default() };
        let mut ctx = Ctx {
            hinst,
            original: "a-b\r\nc-d".into(),
            input: "a-b\r\nc-d".into(),
            memory: &mut memory,
            choice: Choice::Cancel,
            filling: true,
            icons: Vec::new(),
        };
        let hwnd = unsafe {
            CreateDialogParamW(
                Some(hinst),
                res::int_resource(IDD_FORMATS),
                None,
                Some(dlg_proc),
                LPARAM(&mut ctx as *mut Ctx as isize),
            )
        }
        .expect("the dialog template is embedded");
        let cmd = |id: i32, code: u32| unsafe {
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(((code as usize) << 16) | id as u16 as usize)), Some(LPARAM(0)));
        };
        let shown = || dlg::raw_text(hwnd, IDC_FMT_TEXT);
        // The remembered format is selected and applied.
        assert_eq!(shown(), "A-B\r\nC-D");
        assert!(
            !dlg::item(hwnd, IDC_FMT_SEARCH)
                .is_some_and(|h| unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h).as_bool() })
        );
        // Regex replace with a search text typed in.
        select(hwnd, Some(Format::RegexReplace));
        cmd(IDC_FMT_LIST, LBN_SELCHANGE);
        set_text(hwnd, IDC_FMT_SEARCH, "-");
        set_text(hwnd, IDC_FMT_REPLACE, "_");
        assert_eq!(shown(), "a_b\r\nc_d");
        // Apply, then a numbered list of the result.
        cmd(IDC_FMT_APPLY, 0);
        assert_eq!(selected(hwnd), None);
        select(hwnd, Some(Format::NumberedList));
        cmd(IDC_FMT_LIST, LBN_SELCHANGE);
        assert_eq!(shown(), "1. a_b\r\n2. c_d\r\n");
        cmd(IDOK.0, 0);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        dlg::destroy_icons(&mut ctx.icons);
        assert_eq!(ctx.choice, Choice::Text("1. a_b\r\n2. c_d\r\n".into()));
        assert_eq!(memory, Memory { format: Some(Format::NumberedList), search: "-".into(), replace: "_".into() });
    }

    #[test]
    fn none_unedited_pastes_the_original() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let mut memory = Memory::default();
        let mut ctx = Ctx {
            hinst,
            original: "x\r\ny".into(),
            input: "x\r\ny".into(),
            memory: &mut memory,
            choice: Choice::Cancel,
            filling: true,
            icons: Vec::new(),
        };
        let hwnd = unsafe {
            CreateDialogParamW(
                Some(hinst),
                res::int_resource(IDD_FORMATS),
                None,
                Some(dlg_proc),
                LPARAM(&mut ctx as *mut Ctx as isize),
            )
        }
        .unwrap();
        unsafe {
            SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(IDOK.0 as usize)), Some(LPARAM(0)));
            let _ = DestroyWindow(hwnd);
        }
        dlg::destroy_icons(&mut ctx.icons);
        assert_eq!(ctx.choice, Choice::Original);
    }
}
