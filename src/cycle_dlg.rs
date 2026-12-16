//! The formats Z steps through in paste mode (`cycle_formats`), from the
//! Settings dialog's "Formats for Z..." button: every format that can be in
//! the cycle, ticked ones first in their order, with Move up and Move down.
//! Space ticks the selected format.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{
    ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LIST_VIEW_ITEM_STATE_FLAGS, LVCF_WIDTH,
    LVCOLUMNW, LVIF_TEXT, LVIS_FOCUSED, LVIS_SELECTED, LVIS_STATEIMAGEMASK, LVITEMW, LVM_DELETEALLITEMS,
    LVM_ENSUREVISIBLE, LVM_GETITEMSTATE, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETCOLUMNWIDTH,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMSTATE, LVN_ITEMCHANGED, LVNI_SELECTED, LVS_EX_CHECKBOXES,
    LVS_EX_FULLROWSELECT, LVSCW_AUTOSIZE_USEHEADER, NMHDR, NMLISTVIEW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, SendMessageW,
    SetWindowLongPtrW, WM_COMMAND, WM_INITDIALOG, WM_NOTIFY,
};
use windows::core::PWSTR;

use crate::dlg;
use crate::formats::Format;
use crate::res::{self, *};
use crate::wide::to_wide;
use crate::{dlog, foreground};

struct Ctx {
    hinst: HINSTANCE,
    /// Every format that can be in the cycle, and whether it is ticked.
    /// The control's ticks are read back by `sync`.
    rows: Vec<(Format, bool)>,
    ok: bool,
    icons: Vec<HICON>,
}

/// Shows the dialog over `current`. Returns the new list, or None if
/// cancelled. Modal: don't hold app state borrowed across it.
pub fn show(hinst: HINSTANCE, owner: Option<HWND>, current: &[Format]) -> Option<Vec<Format>> {
    unsafe {
        let icc =
            INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES };
        let _ = InitCommonControlsEx(&icc);
    }
    let mut ctx = Ctx { hinst, rows: rows(current), ok: false, icons: Vec::new() };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_CYCLE),
            owner,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        dlog!("formats for Z: DialogBoxParamW returned {r}: {}", windows::core::Error::from_thread());
        return None;
    }
    ctx.ok.then(|| chosen(&ctx.rows))
}

/// The rows for `current`: its formats ticked, in its order, then the other
/// formats that can be in the cycle, unticked.
fn rows(current: &[Format]) -> Vec<(Format, bool)> {
    let ticked = current.iter().copied().filter(|f| f.cyclable()).map(|f| (f, true));
    let rest = Format::ALL.into_iter().filter(|f| f.cyclable() && !current.contains(f)).map(|f| (f, false));
    ticked.chain(rest).collect()
}

/// The ticked formats, in order.
fn chosen(rows: &[(Format, bool)]) -> Vec<Format> {
    rows.iter().filter(|(_, on)| *on).map(|(f, _)| *f).collect()
}

/// The line under the list.
fn about(f: Format) -> &'static str {
    match f {
        // Its own about() is written for the Common Formats window.
        Format::Common => "Opens the Common Formats window when you paste, to choose any format, Regex replace too.",
        _ => f.about(),
    }
}

fn lv(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    let list = dlg::item(hwnd, IDC_CYC_LIST).unwrap_or_default();
    unsafe { SendMessageW(list, msg, Some(WPARAM(w)), Some(LPARAM(l))) }.0
}

fn set_state(hwnd: HWND, row: usize, state: u32, mask: u32) {
    let item = LVITEMW {
        state: LIST_VIEW_ITEM_STATE_FLAGS(state),
        stateMask: LIST_VIEW_ITEM_STATE_FLAGS(mask),
        ..Default::default()
    };
    lv(hwnd, LVM_SETITEMSTATE, row, &item as *const _ as isize);
}

/// The check box state image: 1 = unticked, 2 = ticked.
fn check_state(on: bool) -> u32 {
    (if on { 2 } else { 1 }) << 12
}

fn init(hwnd: HWND, ctx: &mut Ctx) {
    let ex = LVS_EX_FULLROWSELECT | LVS_EX_CHECKBOXES;
    lv(hwnd, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as isize);
    let col = LVCOLUMNW { mask: LVCF_WIDTH, cx: 100, ..Default::default() };
    lv(hwnd, LVM_INSERTCOLUMNW, 0, &col as *const _ as isize);
    fill(hwnd, ctx, 0);
    lv(hwnd, LVM_SETCOLUMNWIDTH, 0, LVSCW_AUTOSIZE_USEHEADER as isize);
    ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
    dlg::to_front(hwnd);
}

/// Shows the rows, selecting row `select`.
fn fill(hwnd: HWND, ctx: &Ctx, select: usize) {
    lv(hwnd, LVM_DELETEALLITEMS, 0, 0);
    for (i, (f, on)) in ctx.rows.iter().enumerate() {
        let mut n = to_wide(f.name());
        let item = LVITEMW { mask: LVIF_TEXT, iItem: i as i32, pszText: PWSTR(n.as_mut_ptr()), ..Default::default() };
        let at = lv(hwnd, LVM_INSERTITEMW, 0, &item as *const _ as isize);
        set_state(hwnd, at as usize, check_state(*on), LVIS_STATEIMAGEMASK.0);
    }
    if ctx.rows.is_empty() {
        return;
    }
    let select = select.min(ctx.rows.len() - 1);
    let sel = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
    set_state(hwnd, select, sel, sel);
    lv(hwnd, LVM_ENSUREVISIBLE, select, 0);
    selection_changed(hwnd, ctx);
}

/// Reads the ticks back from the control (Space and clicks change them).
fn sync(hwnd: HWND, ctx: &mut Ctx) {
    for (i, (_, on)) in ctx.rows.iter_mut().enumerate() {
        let state = lv(hwnd, LVM_GETITEMSTATE, i, LVIS_STATEIMAGEMASK.0 as isize) as u32;
        *on = state & LVIS_STATEIMAGEMASK.0 == check_state(true);
    }
}

fn selected(hwnd: HWND) -> Option<usize> {
    let i = lv(hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
    (i >= 0).then_some(i as usize)
}

/// The line about the selected format, and which moves are possible.
fn selection_changed(hwnd: HWND, ctx: &Ctx) {
    let sel = selected(hwnd);
    let text = sel.and_then(|i| ctx.rows.get(i)).map(|(f, _)| about(*f)).unwrap_or("");
    dlg::set_text(hwnd, IDC_CYC_ABOUT, text);
    dlg::enable(hwnd, IDC_CYC_UP, sel.is_some_and(|i| i > 0));
    dlg::enable(hwnd, IDC_CYC_DOWN, sel.is_some_and(|i| i + 1 < ctx.rows.len()));
}

/// Move up (`up`) or down: swaps the selected row with its neighbour.
fn move_selected(hwnd: HWND, ctx: &mut Ctx, up: bool) {
    let Some(i) = selected(hwnd) else { return };
    let j = if up { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < ctx.rows.len()) };
    let Some(j) = j else { return };
    sync(hwnd, ctx);
    ctx.rows.swap(i, j);
    fill(hwnd, ctx, j);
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
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as i32;
                match id {
                    _ if id == IDOK.0 => {
                        sync(hwnd, ctx);
                        ctx.ok = true;
                        let _ = EndDialog(hwnd, 1);
                    }
                    _ if id == IDCANCEL.0 => {
                        let _ = EndDialog(hwnd, 1);
                    }
                    IDC_CYC_UP => move_selected(hwnd, ctx, true),
                    IDC_CYC_DOWN => move_selected(hwnd, ctx, false),
                    _ => return 0,
                }
                1
            }
            WM_NOTIFY => {
                let hdr = &*(lparam.0 as *const NMHDR);
                if hdr.idFrom == IDC_CYC_LIST as usize && hdr.code == LVN_ITEMCHANGED {
                    let n = &*(lparam.0 as *const NMLISTVIEW);
                    if (n.uNewState ^ n.uOldState) & LVIS_SELECTED.0 != 0 {
                        selection_changed(hwnd, ctx);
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
    use windows::core::PCWSTR;

    #[test]
    fn rows_put_the_cycle_first() {
        let r = rows(&[Format::Uppercase, Format::Common]);
        assert_eq!(&r[..3], &[(Format::Uppercase, true), (Format::Common, true), (Format::TrimFormatting, false)]);
        assert_eq!(r.len(), Format::ALL.iter().filter(|f| f.cyclable()).count());
        assert!(r.iter().all(|(f, _)| f.cyclable()));
        assert_eq!(chosen(&r), vec![Format::Uppercase, Format::Common]);
        assert!(chosen(&rows(&[])).is_empty());
    }

    /// Creates the dialog from the embedded template (hidden): it shows the
    /// ticks, keeps them across a move, and reads them back.
    #[test]
    fn ticks_and_moves() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let mut ctx = Ctx { hinst, rows: rows(&[Format::Lowercase]), ok: false, icons: Vec::new() };
        let hwnd = unsafe {
            CreateDialogParamW(
                Some(hinst),
                res::int_resource(IDD_CYCLE),
                None,
                Some(dlg_proc),
                LPARAM(&mut ctx as *mut Ctx as isize),
            )
        }
        .expect("the dialog template is embedded");
        assert_eq!(lv(hwnd, LVM_GETITEMCOUNT, 0, 0) as usize, ctx.rows.len());
        assert_eq!(selected(hwnd), Some(0));
        // Select the second row (Common Formats), tick it in the control as
        // Space does, and move it up.
        fill(hwnd, &ctx, 1);
        set_state(hwnd, 1, check_state(true), LVIS_STATEIMAGEMASK.0);
        move_selected(hwnd, &mut ctx, true);
        assert_eq!(selected(hwnd), Some(0));
        sync(hwnd, &mut ctx);
        assert_eq!(chosen(&ctx.rows), vec![Format::Common, Format::Lowercase]);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        dlg::destroy_icons(&mut ctx.icons);
    }
}
