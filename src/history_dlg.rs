//! The History window (PLAN.md §1.6): every copy of the last `keep_days`
//! days, to search, preview and paste again.
//!
//! A dialog from the `.rc` file, shown modally like Settings, with its own
//! read-only connection to the database. It changes nothing itself: pasting,
//! copying and deleting go through the app (`Request`), which writes through
//! the worker. The list is a virtual ListView, so thousands of entries cost
//! nothing to show; it is filtered as you type (every word must be in the
//! entry, as in search-paste mode) and sorted by the column clicked.
//!
//! Keys in the list: Space or middle-click pastes into the window that was in
//! front before, Enter (or a double-click) previews, Ctrl+C copies, Ctrl+E
//! exports, Ctrl+H edits (text only), Alt+C holds it (copies it without
//! recording and shows it, like Action Mode B), Del deletes, Ctrl+A selects
//! all, Ctrl+F goes to the search box, F5 reloads. Down in the search box goes
//! to the list. Esc closes.

use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::{
    HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMW, HDM_SETITEMW, ICC_LISTVIEW_CLASSES,
    INITCOMMONCONTROLSEX, InitCommonControlsEx, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW,
    LVHITTESTINFO, LVIF_TEXT, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_ENSUREVISIBLE, LVM_GETHEADER, LVM_GETNEXTITEM,
    LVM_HITTEST, LVM_INSERTCOLUMNW, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMCOUNT,
    LVM_SETITEMSTATE, LVN_COLUMNCLICK, LVN_GETDISPINFOW, LVN_KEYDOWN, LVNI_SELECTED, LVS_EX_DOUBLEBUFFER,
    LVS_EX_FULLROWSELECT, LVS_EX_LABELTIP, NM_DBLCLK, NM_RCLICK, NMHDR, NMLISTVIEW, NMLVDISPINFOW, NMLVKEYDOWN,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_CONTROL, VK_DELETE, VK_DOWN, VK_F5, VK_SPACE,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DWLP_MSGRESULT, DestroyMenu, DialogBoxParamW, EndDialog, GWLP_USERDATA,
    GetClientRect, GetCursorPos, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, IDYES, MB_ICONERROR, MB_ICONINFORMATION,
    MB_ICONWARNING, MB_OK, MB_YESNO, MF_SEPARATOR, MF_STRING, PostMessageW, SendMessageW, SetWindowLongPtrW,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WINDOW_LONG_PTR_INDEX, WM_APP, WM_COMMAND, WM_GETMINMAXINFO,
    WM_INITDIALOG, WM_KEYDOWN, WM_MBUTTONUP, WM_NOTIFY, WM_SIZE, WM_SYSKEYDOWN,
};
use windows::core::PCWSTR;

use crate::dlg::{self, GROW_X, GROW_Y, Layout, MOVE_X, MOVE_Y};
use crate::model::{HistoryRow, Kind};
use crate::res::{self, *};
use crate::search;
use crate::store::{Payload, Store};
use crate::wide::to_wide;
use crate::{dlog, foreground, list, strings};

/// What the window asks the app to do.
pub enum Request<'a> {
    /// Paste into the window of another program that was in front last.
    Paste(&'a Payload),
    /// Put it on the clipboard and record it as a copy.
    Copy(&'a Payload),
    /// Put it on the clipboard and show it, without recording it.
    Hold(&'a Payload),
    /// Open the text entry in the text editor; saves change it.
    Edit(i64, &'a str),
    Delete(Vec<i64>),
    /// Delete every entry.
    Clear,
}

/// The app's side: carries out a request, or says why it couldn't.
pub type Handler<'a> = dyn FnMut(Request) -> Result<(), String> + 'a;

/// Posted to the window when the history changed; wParam 1 = entries were
/// deleted (reload all), 0 = entries were added.
const WM_HIS_REFRESH: u32 = WM_APP + 2;

/// Menu ids of the right-click menu: the buttons' and these.
const CMD_PASTE: i32 = IDC_HIS_PASTE;
const CMD_DELETE: i32 = IDC_HIS_DELETE;
const CMD_COPY: i32 = 1;
const CMD_EXPORT: i32 = 2;
const CMD_HOLD: i32 = 3;
const CMD_EDIT: i32 = 4;

/// Columns: the clip, when it was copied, its size, the program.
const COL_CLIP: usize = 0;
const COL_DATE: usize = 1;
const COL_SIZE: usize = 2;
const COL_FROM: usize = 3;
/// Column widths at 96 DPI; the clip column takes the rest.
const COL_WIDTHS: [i32; 4] = [0, 130, 70, 110];

/// The open window, so a second "History" brings it to the front.
static OPEN: AtomicIsize = AtomicIsize::new(0);

struct Row {
    id: i64,
    created: i64,
    size: u64,
    /// The texts of the columns.
    cols: [Vec<u16>; 4],
    /// For sorting by clip and filtering.
    label_lower: String,
    hay: String,
}

impl Row {
    fn new(r: HistoryRow) -> Row {
        let label = strings::history_label(r.kind, &r.preview);
        let from = r.source_exe.clone().unwrap_or_default();
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        Row {
            id: r.id,
            created: r.created_utc,
            size: r.size,
            cols: [wide(&label), wide(&list::local_time(r.created_utc)), wide(&list::human_size(r.size)), wide(&from)],
            label_lower: label.to_lowercase(),
            hay: search::haystack(r.text.as_deref().unwrap_or(&r.preview)),
        }
    }
}

struct Ctx<'a, 'h> {
    hinst: HINSTANCE,
    store: Store,
    rows: Vec<Row>,
    /// Indices into `rows` of what the list shows, in its order.
    shown: Vec<usize>,
    /// The column sorted by, and whether ascending.
    sort: (usize, bool),
    terms: Vec<String>,
    close_after_paste: bool,
    handler: &'a mut Handler<'h>,
    layout: Option<Layout>,
    /// The highest id loaded, to load only newer ones on a refresh.
    max_id: i64,
    /// A dialog of ours is open over the window: refresh later.
    busy: bool,
    pending: Option<bool>,
    icons: Vec<HICON>,
}

/// Brings the window to the front if it is open; returns whether it was.
pub fn focus_if_open() -> bool {
    let h = OPEN.load(Ordering::Relaxed);
    if h != 0 {
        foreground::bring_to_front(HWND(h as *mut _));
    }
    h != 0
}

/// Tells the open window that the history changed (`removed`: entries were
/// deleted).
pub fn notify(removed: bool) {
    let h = OPEN.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_HIS_REFRESH, WPARAM(removed as usize), LPARAM(0));
        }
    }
}

/// Shows the window for the database at `db`. Modal: don't hold app state
/// borrowed across it.
pub fn show(hinst: HINSTANCE, db: &Path, close_after_paste: bool, handler: &mut Handler) -> Result<(), String> {
    let store = Store::open_read_only(db).map_err(|e| format!("cannot read the history: {e}"))?;
    unsafe {
        let icc =
            INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES };
        let _ = InitCommonControlsEx(&icc);
    }
    let mut ctx = Ctx {
        hinst,
        store,
        rows: Vec::new(),
        shown: Vec::new(),
        sort: (COL_DATE, false),
        terms: Vec::new(),
        close_after_paste,
        handler,
        layout: None,
        max_id: 0,
        busy: false,
        pending: None,
        icons: Vec::new(),
    };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_HISTORY),
            None,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    OPEN.store(0, Ordering::Relaxed);
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        return Err(format!("cannot open the History window: {}", windows::core::Error::from_thread()));
    }
    Ok(())
}

fn list_hwnd(hwnd: HWND) -> HWND {
    dlg::item(hwnd, IDC_HIS_LIST).unwrap_or_default()
}

fn lv(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(list_hwnd(hwnd), msg, Some(WPARAM(w)), Some(LPARAM(l))) }.0
}

fn init(hwnd: HWND, ctx: &mut Ctx) {
    let list = list_hwnd(hwnd);
    let ex = (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as isize;
    lv(hwnd, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex);
    let titles = [strings::HIS_COL_CLIP, strings::HIS_COL_DATE, strings::HIS_COL_SIZE, strings::HIS_COL_FROM];
    for (i, title) in titles.iter().enumerate() {
        let mut t = to_wide(title);
        let col = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
            fmt: if i == COL_SIZE { LVCFMT_RIGHT } else { LVCFMT_LEFT },
            cx: 100,
            pszText: windows::core::PWSTR(t.as_mut_ptr()),
            ..Default::default()
        };
        lv(hwnd, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
    }
    unsafe {
        let _ = SetWindowSubclass(list, Some(list_proc), 1, hwnd.0 as usize);
        if let Some(edit) = dlg::item(hwnd, IDC_HIS_SEARCH) {
            let _ = SetWindowSubclass(edit, Some(search_proc), 2, hwnd.0 as usize);
        }
    }
    let mut items = vec![(IDC_HIS_SEARCH, GROW_X), (IDC_HIS_LIST, GROW_X | GROW_Y), (IDC_HIS_STATUS, MOVE_Y | GROW_X)];
    for id in [IDOK.0, IDC_HIS_PASTE, IDC_HIS_DELETE, IDC_HIS_CLEAR, IDCANCEL.0] {
        items.push((id, MOVE_X | MOVE_Y));
    }
    ctx.layout = Some(Layout::new(hwnd, &items));
    reload(hwnd, ctx, true);
    fit_columns(hwnd);
    ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
    dlg::to_front(hwnd);
}

/// The clip column takes the width the others leave.
fn fit_columns(hwnd: HWND) {
    let list = list_hwnd(hwnd);
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
    let px = |v: i32| v * dpi / 96;
    let mut r = Default::default();
    unsafe {
        let _ = GetClientRect(list, &mut r);
    }
    let others: i32 = COL_WIDTHS[1..].iter().map(|&w| px(w)).sum();
    lv(hwnd, LVM_SETCOLUMNWIDTH, COL_CLIP, (r.right - others).max(px(120)) as isize);
    for (i, &w) in COL_WIDTHS.iter().enumerate().skip(1) {
        lv(hwnd, LVM_SETCOLUMNWIDTH, i, px(w) as isize);
    }
}

/// Loads the history: all of it, or only entries newer than those loaded.
/// The selection is kept.
fn reload(hwnd: HWND, ctx: &mut Ctx, all: bool) {
    let keep = selected_ids(hwnd, ctx);
    let after = if all { 0 } else { ctx.max_id };
    match ctx.store.list_history(after) {
        Ok(rows) => {
            if all {
                ctx.rows.clear();
                ctx.max_id = 0;
            }
            for r in rows {
                ctx.max_id = ctx.max_id.max(r.id);
                ctx.rows.push(Row::new(r));
            }
        }
        Err(e) => dlog!("history window: {e}"),
    }
    refilter(hwnd, ctx);
    select_ids(hwnd, ctx, &keep);
}

/// Applies the search text and the sort order to what the list shows.
fn refilter(hwnd: HWND, ctx: &mut Ctx) {
    let rows = &ctx.rows;
    let mut shown: Vec<usize> = (0..rows.len()).filter(|&i| search::matches(&rows[i].hay, &ctx.terms)).collect();
    let (col, asc) = ctx.sort;
    shown.sort_by(|&a, &b| {
        let (a, b) = (&rows[a], &rows[b]);
        let o = match col {
            COL_CLIP => a.label_lower.cmp(&b.label_lower),
            COL_SIZE => a.size.cmp(&b.size),
            COL_FROM => a.cols[COL_FROM].cmp(&b.cols[COL_FROM]),
            _ => a.created.cmp(&b.created),
        }
        .then(a.id.cmp(&b.id));
        if asc { o } else { o.reverse() }
    });
    ctx.shown = shown;
    lv(hwnd, LVM_SETITEMCOUNT, ctx.shown.len(), 0);
    unsafe {
        let _ = InvalidateRect(Some(list_hwnd(hwnd)), None, true);
    }
    update_status(hwnd, ctx);
    update_sort_arrow(hwnd, ctx);
}

fn update_status(hwnd: HWND, ctx: &Ctx) {
    let bytes: u64 = ctx.rows.iter().map(|r| r.size).sum();
    let text = strings::history_status(ctx.shown.len(), ctx.rows.len(), &list::human_size(bytes));
    dlg::set_text(hwnd, IDC_HIS_STATUS, &text);
}

fn update_sort_arrow(hwnd: HWND, ctx: &Ctx) {
    let header = HWND(lv(hwnd, LVM_GETHEADER, 0, 0) as *mut _);
    for i in 0..COL_WIDTHS.len() {
        let mut hd = HDITEMW { mask: HDI_FORMAT, ..Default::default() };
        unsafe {
            SendMessageW(header, HDM_GETITEMW, Some(WPARAM(i)), Some(LPARAM(&mut hd as *mut _ as isize)));
            hd.fmt.0 &= !(HDF_SORTUP.0 | HDF_SORTDOWN.0);
            if i == ctx.sort.0 {
                hd.fmt.0 |= if ctx.sort.1 { HDF_SORTUP.0 } else { HDF_SORTDOWN.0 };
            }
            SendMessageW(header, HDM_SETITEMW, Some(WPARAM(i)), Some(LPARAM(&hd as *const _ as isize)));
        }
    }
}

/// The ids of the selected entries, in list order; the focused one if none is
/// selected.
fn selected_ids(hwnd: HWND, ctx: &Ctx) -> Vec<i64> {
    let mut out = Vec::new();
    let mut i = -1isize;
    loop {
        i = lv(hwnd, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
        if i < 0 {
            break;
        }
        if let Some(&r) = ctx.shown.get(i as usize) {
            out.push(ctx.rows[r].id);
        }
    }
    out
}

fn set_state(hwnd: HWND, index: isize, state: u32, mask: u32) {
    let item = LVITEMW {
        state: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(state),
        stateMask: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(mask),
        ..Default::default()
    };
    lv(hwnd, LVM_SETITEMSTATE, index as usize, &item as *const _ as isize);
}

/// Selects the entries with these ids (those still shown), the first focused.
fn select_ids(hwnd: HWND, ctx: &Ctx, ids: &[i64]) {
    let sel = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
    set_state(hwnd, -1, 0, sel);
    let mut first = true;
    for (i, &r) in ctx.shown.iter().enumerate() {
        if ids.contains(&ctx.rows[r].id) {
            set_state(hwnd, i as isize, if first { sel } else { LVIS_SELECTED.0 }, sel);
            if first {
                lv(hwnd, LVM_ENSUREVISIBLE, i, 0);
            }
            first = false;
        }
    }
}

/// Selects only the first entry shown, if nothing is selected (so Enter and
/// Space act on it after a search).
fn select_first_if_none(hwnd: HWND, ctx: &Ctx) {
    if !ctx.shown.is_empty() && lv(hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) < 0 {
        let sel = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
        set_state(hwnd, 0, sel, sel);
        lv(hwnd, LVM_ENSUREVISIBLE, 0, 0);
    }
}

fn message(hwnd: HWND, text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    dlg::message(hwnd, text, strings::HISTORY_TITLE, flags)
}

/// What the selected entries put on the clipboard: one entry as it is; text
/// from several, one after the other, on separate lines.
fn payload(ctx: &Ctx, ids: &[i64]) -> Result<Option<(Kind, Payload)>, String> {
    let load = |id: i64| ctx.store.history_payload(id).map_err(|e| format!("cannot read the history: {e}"));
    match ids {
        [] => Ok(None),
        [id] => load(*id),
        _ => {
            let mut texts = Vec::new();
            for &id in ids {
                if let Some((Kind::Text, p)) = load(id)? {
                    texts.extend(p.text);
                }
            }
            if texts.is_empty() {
                return load(ids[0]);
            }
            Ok(Some((Kind::Text, Payload { text: Some(texts.join("\r\n")), formats: Vec::new() })))
        }
    }
}

fn paste(hwnd: HWND, ctx: &mut Ctx) {
    let ids = selected_ids(hwnd, ctx);
    let p = match payload(ctx, &ids) {
        Ok(Some((_, p))) => p,
        Ok(None) => return,
        Err(e) => {
            message(hwnd, &e, MB_OK | MB_ICONERROR);
            return;
        }
    };
    dlog!("history window: pasting {} entries", ids.len());
    match (ctx.handler)(Request::Paste(&p)) {
        Ok(()) if ctx.close_after_paste => unsafe {
            let _ = EndDialog(hwnd, 1);
        },
        Ok(()) => {
            // Let the paste arrive before taking the focus back.
            std::thread::sleep(std::time::Duration::from_millis(200));
            foreground::bring_to_front(hwnd);
        }
        Err(e) => {
            foreground::bring_to_front(hwnd);
            message(hwnd, &strings::paste_failed_toast(&e), MB_OK | MB_ICONERROR);
        }
    }
}

fn copy(hwnd: HWND, ctx: &mut Ctx) {
    let ids = selected_ids(hwnd, ctx);
    match payload(ctx, &ids) {
        Ok(Some((_, p))) => {
            if let Err(e) = (ctx.handler)(Request::Copy(&p)) {
                message(hwnd, &strings::copy_failed(&e), MB_OK | MB_ICONERROR);
            }
        }
        Ok(None) => {}
        Err(e) => {
            message(hwnd, &e, MB_OK | MB_ICONERROR);
        }
    }
}

/// Alt+C: copy it without recording it, and show it.
fn hold(hwnd: HWND, ctx: &mut Ctx) {
    let ids = selected_ids(hwnd, ctx);
    match payload(ctx, &ids) {
        Ok(Some((_, p))) => {
            if let Err(e) = (ctx.handler)(Request::Hold(&p)) {
                message(hwnd, &strings::copy_failed(&e), MB_OK | MB_ICONERROR);
            }
        }
        Ok(None) => {}
        Err(e) => {
            message(hwnd, &e, MB_OK | MB_ICONERROR);
        }
    }
}

/// Ctrl+H: the first selected entry, in the text editor.
fn edit(hwnd: HWND, ctx: &mut Ctx) {
    let ids = selected_ids(hwnd, ctx);
    let Some(&id) = ids.first() else { return };
    match ctx.store.history_payload(id) {
        Ok(Some((Kind::Text, Payload { text: Some(t), .. }))) => {
            if let Err(e) = (ctx.handler)(Request::Edit(id, &t)) {
                message(hwnd, &strings::edit_failed_toast(&e), MB_OK | MB_ICONERROR);
            }
        }
        Ok(Some(_)) => {
            message(hwnd, strings::EDIT_HISTORY_TEXT_ONLY, MB_OK | MB_ICONINFORMATION);
        }
        Ok(None) => {
            message(hwnd, strings::HISTORY_GONE, MB_OK | MB_ICONWARNING);
        }
        Err(e) => {
            message(hwnd, &e.to_string(), MB_OK | MB_ICONERROR);
        }
    }
}

fn export(hwnd: HWND, ctx: &mut Ctx) {
    let ids = selected_ids(hwnd, ctx);
    let saved = payload(ctx, &ids).and_then(|p| {
        let Some((kind, p)) = p else { return Ok(None) };
        let (ext, bytes) = crate::capture::export_bytes(kind, &p).ok_or(strings::EXPORT_NOTHING)?;
        crate::app::export_file(ext, &bytes).map(Some)
    });
    match saved {
        Ok(Some(path)) => {
            message(hwnd, &strings::history_exported(&path.display().to_string()), MB_OK | MB_ICONINFORMATION);
        }
        Ok(None) => {}
        Err(e) => {
            message(hwnd, &strings::export_failed_toast(&e), MB_OK | MB_ICONERROR);
        }
    }
}

fn delete(hwnd: HWND, ctx: &mut Ctx) {
    let ids = selected_ids(hwnd, ctx);
    if ids.is_empty() {
        return;
    }
    // The entry after the first deleted one gets the selection.
    let first = lv(hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
    if let Err(e) = (ctx.handler)(Request::Delete(ids.clone())) {
        message(hwnd, &e, MB_OK | MB_ICONERROR);
        return;
    }
    ctx.rows.retain(|r| !ids.contains(&r.id));
    refilter(hwnd, ctx);
    if !ctx.shown.is_empty() {
        let i = (first.max(0) as usize).min(ctx.shown.len() - 1);
        let next = ctx.rows[ctx.shown[i]].id;
        select_ids(hwnd, ctx, &[next]);
    }
}

fn clear(hwnd: HWND, ctx: &mut Ctx) {
    if ctx.rows.is_empty() {
        return;
    }
    if message(hwnd, &strings::history_clear_prompt(ctx.rows.len()), MB_YESNO | MB_ICONWARNING) != IDYES.0 {
        return;
    }
    if let Err(e) = (ctx.handler)(Request::Clear) {
        message(hwnd, &e, MB_OK | MB_ICONERROR);
        return;
    }
    ctx.rows.clear();
    refilter(hwnd, ctx);
}

fn preview(hwnd: HWND, ctx: &mut Ctx) {
    select_first_if_none(hwnd, ctx);
    let ids = selected_ids(hwnd, ctx);
    let Some(&id) = ids.first() else { return };
    let loaded = ctx.store.history_payload(id).map_err(|e| e.to_string());
    let Ok(Some((kind, p))) = loaded else {
        message(hwnd, strings::HISTORY_GONE, MB_OK | MB_ICONWARNING);
        return;
    };
    let find = dlg::raw_text(hwnd, IDC_HIS_SEARCH);
    ctx.busy = true;
    crate::preview_dlg::show(ctx.hinst, hwnd, kind, &p, &find, &mut *ctx.handler);
    ctx.busy = false;
    if let Some(all) = ctx.pending.take() {
        reload(hwnd, ctx, all);
    }
}

fn context_menu(hwnd: HWND, ctx: &mut Ctx) {
    if selected_ids(hwnd, ctx).is_empty() {
        return;
    }
    let items: [(i32, &str); 8] = [
        (IDOK.0, strings::HIS_MENU_PREVIEW),
        (CMD_PASTE, strings::HIS_MENU_PASTE),
        (CMD_COPY, strings::HIS_MENU_COPY),
        (CMD_HOLD, strings::HIS_MENU_HOLD),
        (CMD_EDIT, strings::HIS_MENU_EDIT),
        (CMD_EXPORT, strings::HIS_MENU_EXPORT),
        (0, ""),
        (CMD_DELETE, strings::HIS_MENU_DELETE),
    ];
    let cmd = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (id, text) in items {
            if id == 0 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            } else {
                let t = to_wide(text);
                let _ = AppendMenuW(menu, MF_STRING, id as usize, PCWSTR(t.as_ptr()));
            }
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let id = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pt.x, pt.y, hwnd, None).0;
        let _ = DestroyMenu(menu);
        id
    };
    match cmd {
        CMD_COPY => copy(hwnd, ctx),
        CMD_HOLD => hold(hwnd, ctx),
        CMD_EDIT => edit(hwnd, ctx),
        CMD_EXPORT => export(hwnd, ctx),
        0 => {}
        id => on_command(hwnd, ctx, id, 0),
    }
}

fn on_command(hwnd: HWND, ctx: &mut Ctx, id: i32, code: u32) {
    const EN_CHANGE: u32 = 0x0300;
    match id {
        _ if id == IDOK.0 => preview(hwnd, ctx),
        _ if id == IDCANCEL.0 => unsafe {
            let _ = EndDialog(hwnd, 1);
        },
        IDC_HIS_PASTE => {
            select_first_if_none(hwnd, ctx);
            paste(hwnd, ctx);
        }
        IDC_HIS_DELETE => delete(hwnd, ctx),
        IDC_HIS_CLEAR => clear(hwnd, ctx),
        IDC_HIS_SEARCH if code == EN_CHANGE => {
            ctx.terms = search::terms(&dlg::raw_text(hwnd, IDC_HIS_SEARCH));
            let keep = selected_ids(hwnd, ctx);
            refilter(hwnd, ctx);
            select_ids(hwnd, ctx, &keep);
        }
        _ => {}
    }
}

/// A key in the list (LVN_KEYDOWN).
fn on_list_key(hwnd: HWND, ctx: &mut Ctx, vk: u16) {
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    match vk {
        _ if vk == VK_SPACE.0 => paste(hwnd, ctx),
        _ if vk == VK_DELETE.0 => delete(hwnd, ctx),
        _ if vk == VK_F5.0 => reload(hwnd, ctx, true),
        0x43 if ctrl => copy(hwnd, ctx),
        0x45 if ctrl => export(hwnd, ctx),
        0x48 if ctrl => edit(hwnd, ctx),
        0x41 if ctrl => set_state(hwnd, -1, LVIS_SELECTED.0, LVIS_SELECTED.0),
        0x46 if ctrl => focus_search(hwnd),
        _ => {}
    }
}

fn focus_search(hwnd: HWND) {
    if let Some(edit) = dlg::item(hwnd, IDC_HIS_SEARCH) {
        unsafe {
            let _ = SetFocus(Some(edit));
            SendMessageW(edit, windows::Win32::UI::Controls::EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }
}

fn on_notify(hwnd: HWND, ctx: &mut Ctx, lparam: LPARAM) -> isize {
    let hdr = unsafe { &*(lparam.0 as *const NMHDR) };
    if hdr.idFrom != IDC_HIS_LIST as usize {
        return 0;
    }
    match hdr.code {
        LVN_GETDISPINFOW => {
            let di = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
            let item = &mut di.item;
            if item.mask & LVIF_TEXT == LVIF_TEXT
                && let Some(&r) = ctx.shown.get(item.iItem as usize)
                && let Some(text) = ctx.rows[r].cols.get(item.iSubItem as usize)
                && item.cchTextMax > 0
                && !item.pszText.is_null()
            {
                let n = (text.len() - 1).min(item.cchTextMax as usize - 1);
                unsafe {
                    std::ptr::copy_nonoverlapping(text.as_ptr(), item.pszText.0, n);
                    *item.pszText.0.add(n) = 0;
                }
            }
        }
        LVN_COLUMNCLICK => {
            let nm = unsafe { &*(lparam.0 as *const NMLISTVIEW) };
            let col = nm.iSubItem as usize;
            // A new column sorts newest, largest or A first.
            ctx.sort = if ctx.sort.0 == col { (col, !ctx.sort.1) } else { (col, col == COL_CLIP || col == COL_FROM) };
            let keep = selected_ids(hwnd, ctx);
            refilter(hwnd, ctx);
            select_ids(hwnd, ctx, &keep);
        }
        LVN_KEYDOWN => {
            let k = unsafe { &*(lparam.0 as *const NMLVKEYDOWN) };
            on_list_key(hwnd, ctx, k.wVKey);
        }
        NM_DBLCLK => preview(hwnd, ctx),
        NM_RCLICK => context_menu(hwnd, ctx),
        _ => {}
    }
    0
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
            OPEN.store(hwnd.0 as isize, Ordering::Relaxed);
            init(hwnd, &mut *(lparam.0 as *mut Ctx));
            focus_search(hwnd);
            // The focus was set here.
            return 0;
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
                on_command(hwnd, ctx, (wparam.0 & 0xFFFF) as i32, ((wparam.0 >> 16) & 0xFFFF) as u32);
                1
            }
            WM_NOTIFY => {
                let r = on_notify(hwnd, ctx, lparam);
                SetWindowLongPtrW(hwnd, WINDOW_LONG_PTR_INDEX(DWLP_MSGRESULT as i32), r);
                1
            }
            WM_SIZE => {
                if let Some(l) = &ctx.layout {
                    l.apply(hwnd, (lparam.0 & 0xFFFF) as i32, ((lparam.0 >> 16) & 0xFFFF) as i32);
                    fit_columns(hwnd);
                }
                1
            }
            WM_GETMINMAXINFO => {
                if let Some(l) = &ctx.layout {
                    l.limit(lparam);
                }
                1
            }
            WM_HIS_REFRESH => {
                let all = wparam.0 != 0;
                if ctx.busy {
                    ctx.pending = Some(ctx.pending.unwrap_or(false) || all);
                } else {
                    reload(hwnd, ctx, all);
                }
                1
            }
            _ => 0,
        }
    }
}

/// The list: a middle-click pastes the entry under the mouse; Alt+C holds the
/// selected entry (a list doesn't report keys with Alt).
unsafe extern "system" fn list_proc(
    list: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    dlg_hwnd: usize,
) -> LRESULT {
    if msg == WM_SYSKEYDOWN && wparam.0 == 0x43 {
        let dlg_hwnd = HWND(dlg_hwnd as *mut _);
        dlg::drop_syschar(list);
        let ctx = unsafe { GetWindowLongPtrW(dlg_hwnd, GWLP_USERDATA) } as *mut Ctx;
        if !ctx.is_null() {
            hold(dlg_hwnd, unsafe { &mut *ctx });
        }
        return LRESULT(0);
    }
    if msg == WM_MBUTTONUP {
        let dlg_hwnd = HWND(dlg_hwnd as *mut _);
        let mut hit = LVHITTESTINFO {
            pt: POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 },
            ..Default::default()
        };
        let i =
            unsafe { SendMessageW(list, LVM_HITTEST, Some(WPARAM(0)), Some(LPARAM(&mut hit as *mut _ as isize))) }.0;
        let ctx = unsafe { GetWindowLongPtrW(dlg_hwnd, GWLP_USERDATA) } as *mut Ctx;
        if i >= 0 && !ctx.is_null() {
            let sel = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
            set_state(dlg_hwnd, -1, 0, sel);
            set_state(dlg_hwnd, i as isize, sel, sel);
            paste(dlg_hwnd, unsafe { &mut *ctx });
        }
        return LRESULT(0);
    }
    if msg == windows::Win32::UI::WindowsAndMessaging::WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(list, Some(list_proc), 1);
        }
    }
    unsafe { DefSubclassProc(list, msg, wparam, lparam) }
}

/// The search box: Down goes to the list, F5 reloads.
unsafe extern "system" fn search_proc(
    edit: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    dlg_hwnd: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN {
        let dlg_hwnd = HWND(dlg_hwnd as *mut _);
        let ctx = unsafe { GetWindowLongPtrW(dlg_hwnd, GWLP_USERDATA) } as *mut Ctx;
        if !ctx.is_null() {
            let ctx = unsafe { &mut *ctx };
            if wparam.0 as u16 == VK_DOWN.0 {
                select_first_if_none(dlg_hwnd, ctx);
                let list = list_hwnd(dlg_hwnd);
                unsafe {
                    let _ = SetFocus(Some(list));
                }
                return LRESULT(0);
            }
            if wparam.0 as u16 == VK_F5.0 {
                reload(dlg_hwnd, ctx, true);
                return LRESULT(0);
            }
        }
    }
    if msg == windows::Win32::UI::WindowsAndMessaging::WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(edit, Some(search_proc), 2);
        }
    }
    unsafe { DefSubclassProc(edit, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NewHistory;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{CreateDialogParamW, DestroyWindow};

    /// Creates the window from the embedded template (hidden) over a database
    /// with a few entries: it lists them newest first, filters as you type,
    /// and deletes through the handler.
    #[test]
    fn window_lists_filters_and_deletes() {
        let dir = std::env::temp_dir().join(format!("clipjump-rs-hisdlg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("clipjump-rs.db");
        let w = Store::open(&db).unwrap();
        let entry = |t: &str, at: i64| NewHistory {
            created_utc: at,
            kind: Kind::Text,
            preview: t.into(),
            text: Some(t.into()),
            data: None,
            source_exe: None,
        };
        let a = w.add_history(&entry("Älpha one", 1000)).unwrap();
        let b = w.add_history(&entry("beta two", 2000)).unwrap();
        let c = w.add_history(&entry("alpha three", 3000)).unwrap();

        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let mut deleted = Vec::new();
        let mut handler = |r: Request| {
            if let Request::Delete(ids) = r {
                deleted.extend(ids);
            }
            Ok(())
        };
        let mut ctx = Ctx {
            hinst,
            store: Store::open_read_only(&db).unwrap(),
            rows: Vec::new(),
            shown: Vec::new(),
            sort: (COL_DATE, false),
            terms: Vec::new(),
            close_after_paste: true,
            handler: &mut handler,
            layout: None,
            max_id: 0,
            busy: false,
            pending: None,
            icons: Vec::new(),
        };
        let hwnd = unsafe {
            CreateDialogParamW(
                Some(hinst),
                res::int_resource(IDD_HISTORY),
                None,
                Some(dlg_proc),
                LPARAM(&mut ctx as *mut Ctx as isize),
            )
        }
        .expect("the dialog template is embedded");
        let ids = |ctx: &Ctx| ctx.shown.iter().map(|&i| ctx.rows[i].id).collect::<Vec<_>>();
        assert_eq!(ids(&ctx), [c, b, a], "newest first");
        // Search is case-insensitive, beyond ASCII too.
        dlg::set_text(hwnd, IDC_HIS_SEARCH, "älpha");
        assert_eq!(ids(&ctx), [a]);
        dlg::set_text(hwnd, IDC_HIS_SEARCH, "ALPHA");
        assert_eq!(ids(&ctx), [c]);
        dlg::set_text(hwnd, IDC_HIS_SEARCH, "");
        // Sort by clip, A first.
        ctx.sort = (COL_CLIP, true);
        refilter(hwnd, &mut ctx);
        assert_eq!(ids(&ctx), [c, b, a]);
        ctx.sort = (COL_DATE, false);
        refilter(hwnd, &mut ctx);
        // Delete the selected entry.
        select_ids(hwnd, &ctx, &[b]);
        assert_eq!(selected_ids(hwnd, &ctx), [b]);
        delete(hwnd, &mut ctx);
        assert_eq!(ids(&ctx), [c, a]);
        assert_eq!(selected_ids(hwnd, &ctx), [a], "the next one is selected");
        // A new entry shows on a refresh.
        let d = w.add_history(&entry("delta", 4000)).unwrap();
        reload(hwnd, &mut ctx, false);
        assert_eq!(ids(&ctx), [d, c, a]);
        assert!(
            dlg::raw_text(hwnd, IDC_HIS_STATUS).starts_with("3 entries"),
            "{}",
            dlg::raw_text(hwnd, IDC_HIS_STATUS)
        );
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        OPEN.store(0, Ordering::Relaxed);
        dlg::destroy_icons(&mut ctx.icons);
        drop(ctx);
        assert_eq!(deleted, [b]);
        drop(w);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
