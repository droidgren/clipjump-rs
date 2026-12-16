//! The ignore list (Action Mode L, and "Ignore list..." in the Settings
//! dialog; PLAN.md §1.11): programs, by exe name, and windows, by class, in
//! which copies aren't recorded and Ctrl+V is a normal paste.
//!
//! "Pick a window" waits for a click on another program's window, then asks
//! (a menu at the mouse) whether to ignore that program or that window class.
//! The dialog stays open meanwhile; Esc cancels. The click is noticed by
//! polling the mouse button, so no mouse hook is needed.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Controls::{
    ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT,
    LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_DELETEALLITEMS, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_INSERTITEMW,
    LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVN_KEYDOWN, LVNI_SELECTED,
    LVS_EX_FULLROWSELECT, LVSCW_AUTOSIZE_USEHEADER, NMHDR, NMLVKEYDOWN,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_DELETE, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, DialogBoxParamW, EndDialog, GA_ROOT, GWLP_USERDATA, GetAncestor,
    GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowThreadProcessId, HICON, IDCANCEL, IDOK, KillTimer,
    MB_ICONWARNING, MB_OK, MF_SEPARATOR, MF_STRING, SM_SWAPBUTTON, SendMessageW, SetTimer, SetWindowLongPtrW,
    TPM_RETURNCMD, TrackPopupMenuEx, WM_COMMAND, WM_INITDIALOG, WM_NOTIFY, WM_TIMER, WindowFromPoint,
};
use windows::core::{PCWSTR, PWSTR};

use crate::dlg;
use crate::res::{self, *};
use crate::settings;
use crate::wide::to_wide;
use crate::{dlog, foreground, strings, tags_dlg};

/// The lists: exe names and window classes.
pub type Lists = (Vec<String>, Vec<String>);

const TIMER_PICK: usize = 1;
const PICK_POLL_MS: u32 = 50;
const PICK_TIMEOUT: Duration = Duration::from_secs(30);

/// Menu ids after a pick.
const PICK_PROGRAM: i32 = 1;
const PICK_CLASS: i32 = 2;

struct Pick {
    /// The window under the mouse when the button went down.
    pressed: Option<HWND>,
    until: Instant,
}

struct Ctx {
    hinst: HINSTANCE,
    apps: Vec<String>,
    classes: Vec<String>,
    ok: bool,
    pick: Option<Pick>,
    icons: Vec<HICON>,
}

/// Shows the dialog over `lists`. Returns the new lists, or None if
/// cancelled. Modal: don't hold app state borrowed across it.
pub fn show(hinst: HINSTANCE, owner: Option<HWND>, lists: &Lists) -> Option<Lists> {
    unsafe {
        let icc =
            INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES };
        let _ = InitCommonControlsEx(&icc);
    }
    let mut ctx =
        Ctx { hinst, apps: lists.0.clone(), classes: lists.1.clone(), ok: false, pick: None, icons: Vec::new() };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_IGNORE),
            owner,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("ignore list: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return None;
    }
    ctx.ok.then_some((ctx.apps, ctx.classes))
}

fn lv(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    let list = dlg::item(hwnd, IDC_IGN_LIST).unwrap_or_default();
    unsafe { SendMessageW(list, msg, Some(WPARAM(w)), Some(LPARAM(l))) }.0
}

fn init(hwnd: HWND, ctx: &mut Ctx) {
    lv(hwnd, LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_FULLROWSELECT as usize, LVS_EX_FULLROWSELECT as isize);
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
    for (i, (title, width)) in [(strings::IGN_COL_NAME, 210), (strings::IGN_COL_KIND, 100)].into_iter().enumerate() {
        let mut t = to_wide(title);
        let col = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH,
            cx: width * dpi / 96,
            pszText: PWSTR(t.as_mut_ptr()),
            ..Default::default()
        };
        lv(hwnd, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
    }
    fill(hwnd, ctx, None);
    ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
    dlg::to_front(hwnd);
}

/// The rows: programs first, then window classes.
fn rows(ctx: &Ctx) -> Vec<(&str, &'static str)> {
    let apps = ctx.apps.iter().map(|a| (a.as_str(), strings::IGN_KIND_PROGRAM));
    apps.chain(ctx.classes.iter().map(|c| (c.as_str(), strings::IGN_KIND_CLASS))).collect()
}

/// Shows the lists, selecting row `select` (or the last if past the end).
fn fill(hwnd: HWND, ctx: &Ctx, select: Option<usize>) {
    lv(hwnd, LVM_DELETEALLITEMS, 0, 0);
    let rows = rows(ctx);
    for (i, (name, kind)) in rows.iter().enumerate() {
        let mut n = to_wide(name);
        let item = LVITEMW { mask: LVIF_TEXT, iItem: i as i32, pszText: PWSTR(n.as_mut_ptr()), ..Default::default() };
        let at = lv(hwnd, LVM_INSERTITEMW, 0, &item as *const _ as isize);
        let mut k = to_wide(kind);
        let sub = LVITEMW { iSubItem: 1, pszText: PWSTR(k.as_mut_ptr()), ..Default::default() };
        lv(hwnd, LVM_SETITEMTEXTW, at as usize, &sub as *const _ as isize);
    }
    lv(hwnd, LVM_SETCOLUMNWIDTH, 1, LVSCW_AUTOSIZE_USEHEADER as isize);
    if let Some(s) = select.filter(|_| !rows.is_empty()) {
        let sel = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
        let item = LVITEMW {
            state: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(sel),
            stateMask: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(sel),
            ..Default::default()
        };
        lv(hwnd, LVM_SETITEMSTATE, s.min(rows.len() - 1), &item as *const _ as isize);
    }
    dlg::enable(hwnd, IDC_IGN_REMOVE, !rows.is_empty());
    if ctx.pick.is_none() {
        dlg::set_text(hwnd, IDC_IGN_STATUS, strings::IGN_HINT);
    }
}

/// Adds a name to a list unless it is there already (any case). Returns the
/// row it is in.
fn add(ctx: &mut Ctx, name: &str, class: bool) -> usize {
    let list = if class { &mut ctx.classes } else { &mut ctx.apps };
    let i = match list.iter().position(|x| x.eq_ignore_ascii_case(name)) {
        Some(i) => i,
        None => {
            list.push(name.to_string());
            list.len() - 1
        }
    };
    if class { ctx.apps.len() + i } else { i }
}

/// "Add a program..." or "Add a window class...": asks for the name.
fn ask_add(hwnd: HWND, ctx: &mut Ctx, class: bool) {
    let (title, prompt) = if class {
        (strings::IGN_ADD_CLASS_TITLE, strings::IGN_ADD_CLASS_PROMPT)
    } else {
        (strings::IGN_ADD_PROGRAM_TITLE, strings::IGN_ADD_PROGRAM_PROMPT)
    };
    let Some(name) = tags_dlg::ask(ctx.hinst, title, prompt, "") else { return };
    let name = name.trim().to_string();
    if name.is_empty() {
        return;
    }
    let checked = if class { settings::check_class_name(&name) } else { settings::check_app_name(&name) };
    if let Err(e) = checked {
        let what = if class { strings::IGN_KIND_CLASS } else { strings::IGN_KIND_PROGRAM };
        dlg::message(hwnd, &strings::invalid_field(what, &e), strings::IGN_TITLE, MB_OK | MB_ICONWARNING);
        return;
    }
    let row = add(ctx, &name, class);
    fill(hwnd, ctx, Some(row));
}

fn remove(hwnd: HWND, ctx: &mut Ctx) {
    let i = lv(hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
    if i < 0 {
        return;
    }
    let i = i as usize;
    if i < ctx.apps.len() {
        ctx.apps.remove(i);
    } else if i - ctx.apps.len() < ctx.classes.len() {
        ctx.classes.remove(i - ctx.apps.len());
    }
    fill(hwnd, ctx, Some(i));
}

fn start_pick(hwnd: HWND, ctx: &mut Ctx) {
    ctx.pick = Some(Pick { pressed: None, until: Instant::now() + PICK_TIMEOUT });
    dlg::set_text(hwnd, IDC_IGN_STATUS, strings::IGN_PICKING);
    unsafe {
        SetTimer(Some(hwnd), TIMER_PICK, PICK_POLL_MS, None);
    }
}

fn stop_pick(hwnd: HWND, ctx: &mut Ctx) {
    ctx.pick = None;
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_PICK);
    }
    dlg::set_text(hwnd, IDC_IGN_STATUS, strings::IGN_HINT);
}

fn down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// The window of another program under the mouse, if any.
fn window_under_mouse() -> Option<HWND> {
    let mut pt = POINT::default();
    unsafe {
        GetCursorPos(&mut pt).ok()?;
        let w = GetAncestor(WindowFromPoint(pt), GA_ROOT);
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        (pid != 0 && pid != std::process::id() && !foreground::is_shell_window(w)).then_some(w)
    }
}

/// The pick timer: waits for a press and release of the main mouse button
/// over another program's window.
fn on_pick_timer(hwnd: HWND, ctx: &mut Ctx) {
    let Some(pick) = &mut ctx.pick else { return };
    if down(VK_ESCAPE.0) || Instant::now() > pick.until {
        stop_pick(hwnd, ctx);
        return;
    }
    // GetAsyncKeyState reports the physical buttons.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let button = down(if swapped { VK_RBUTTON.0 } else { VK_LBUTTON.0 });
    match pick.pressed {
        None if button => pick.pressed = window_under_mouse(),
        Some(w) if !button => {
            stop_pick(hwnd, ctx);
            picked(hwnd, ctx, w);
        }
        _ => {}
    }
}

/// A window was clicked: ignore its program or its class?
fn picked(hwnd: HWND, ctx: &mut Ctx, w: HWND) {
    let (exe, class) = foreground::window_program(w);
    foreground::bring_to_front(hwnd);
    let mut items: Vec<(i32, String)> = Vec::new();
    if let Some(e) = &exe {
        items.push((PICK_PROGRAM, strings::ign_pick_program(e)));
    }
    if let Some(c) = &class {
        items.push((PICK_CLASS, strings::ign_pick_class(c)));
    }
    if items.is_empty() {
        return;
    }
    let cmd = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (id, text) in &items {
            let t = to_wide(text);
            let _ = AppendMenuW(menu, MF_STRING, *id as usize, PCWSTR(t.as_ptr()));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let t = to_wide(strings::IGN_PICK_CANCEL);
        let _ = AppendMenuW(menu, MF_STRING, 0xFFFF, PCWSTR(t.as_ptr()));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let id = TrackPopupMenuEx(menu, TPM_RETURNCMD.0, pt.x, pt.y, hwnd, None).0;
        let _ = DestroyMenu(menu);
        id
    };
    let row = match (cmd, exe, class) {
        (PICK_PROGRAM, Some(e), _) => add(ctx, &e, false),
        (PICK_CLASS, _, Some(c)) => add(ctx, &c, true),
        _ => return,
    };
    fill(hwnd, ctx, Some(row));
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
            init(hwnd, &mut *(lparam.0 as *mut Ctx));
            return 1;
        }
        let ctx = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ctx;
        if ctx.is_null() {
            return 0;
        }
        let ctx = &mut *ctx;
        match msg {
            dlg::WM_DLG_FRONT => {
                foreground::bring_to_front(hwnd);
                1
            }
            WM_TIMER if wparam.0 == TIMER_PICK => {
                on_pick_timer(hwnd, ctx);
                1
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as i32;
                match id {
                    _ if id == IDOK.0 => {
                        ctx.ok = true;
                        let _ = EndDialog(hwnd, 1);
                    }
                    // Esc during a pick cancels the pick only.
                    _ if id == IDCANCEL.0 && ctx.pick.is_some() => stop_pick(hwnd, ctx),
                    _ if id == IDCANCEL.0 => {
                        let _ = EndDialog(hwnd, 1);
                    }
                    IDC_IGN_PICK => start_pick(hwnd, ctx),
                    IDC_IGN_ADD_PROGRAM => ask_add(hwnd, ctx, false),
                    IDC_IGN_ADD_CLASS => ask_add(hwnd, ctx, true),
                    IDC_IGN_REMOVE => remove(hwnd, ctx),
                    _ => return 0,
                }
                1
            }
            WM_NOTIFY => {
                let hdr = &*(lparam.0 as *const NMHDR);
                if hdr.idFrom == IDC_IGN_LIST as usize && hdr.code == LVN_KEYDOWN {
                    let k = &*(lparam.0 as *const NMLVKEYDOWN);
                    if k.wVKey == VK_DELETE.0 {
                        remove(hwnd, ctx);
                    }
                }
                0
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Controls::LVM_GETITEMCOUNT;
    use windows::Win32::UI::WindowsAndMessaging::{CreateDialogParamW, DestroyWindow};

    /// Creates the dialog from the embedded template (hidden): it lists both
    /// lists, adds without duplicates and removes the selected row.
    #[test]
    fn lists_adds_and_removes() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let mut ctx = Ctx {
            hinst,
            apps: vec!["KeePass.exe".into()],
            classes: vec!["Notepad".into()],
            ok: false,
            pick: None,
            icons: Vec::new(),
        };
        let hwnd = unsafe {
            CreateDialogParamW(
                Some(hinst),
                res::int_resource(IDD_IGNORE),
                None,
                Some(dlg_proc),
                LPARAM(&mut ctx as *mut Ctx as isize),
            )
        }
        .expect("the dialog template is embedded");
        assert_eq!(lv(hwnd, LVM_GETITEMCOUNT, 0, 0), 2);
        assert_eq!(add(&mut ctx, "keepass.EXE", false), 0, "no duplicates");
        assert_eq!(add(&mut ctx, "Chrome_WidgetWin_1", true), 2);
        assert_eq!(add(&mut ctx, "a.exe", false), 1);
        fill(hwnd, &ctx, Some(2));
        assert_eq!(lv(hwnd, LVM_GETITEMCOUNT, 0, 0), 4);
        // Row 2 is the first class, Notepad.
        remove(hwnd, &mut ctx);
        assert_eq!((ctx.apps.len(), ctx.classes.as_slice()), (2, &["Chrome_WidgetWin_1".to_string()][..]));
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        dlg::destroy_icons(&mut ctx.icons);
    }
}
