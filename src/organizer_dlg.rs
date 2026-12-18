//! The Channel Organizer (Action Mode O, the tray menu; PLAN.md §1.4): the
//! channels on the left, the clips of the one selected on the right, newest
//! first, as paste mode shows them.
//!
//! Like the History window it is modal with the app state released, and
//! changes nothing itself: every change is a `Request` to the app, which
//! updates its lists at once and writes through the worker. Afterwards the
//! window asks the app for a fresh `Snapshot`. The app also asks it to
//! refresh (`notify`) when clips change elsewhere.
//!
//! Keys in the channel list: Enter makes the channel active, F2 renames, Del
//! deletes, Alt+Up and Alt+Down move it, Alt+Enter sets its limits. In the clip list: Enter previews,
//! Space pastes into the window that was in front before, Ctrl+H edits,
//! Alt+Up and Alt+Down move the clip, Alt+X and Alt+C move or copy it to a
//! channel, Del deletes, Ctrl+J joins the selected text clips into a new one,
//! Ctrl+O opens paste mode on the clip, Alt+Enter shows its properties.
//! Ctrl+N makes a new clip, Ctrl+F goes to the Find box (which filters the
//! clips as you type), Ctrl+Shift+N makes a new channel, F5 refreshes.
//!
//! Several clips can be selected: Join and Delete take them all; the other
//! commands need exactly one.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::{
    EM_SETSEL, ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH,
    LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW, LVIF_TEXT, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_ENSUREVISIBLE,
    LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMCOUNT,
    LVM_SETITEMSTATE, LVN_GETDISPINFOW, LVN_ITEMCHANGED, LVN_KEYDOWN, LVNI_SELECTED, LVS_EX_DOUBLEBUFFER,
    LVS_EX_FULLROWSELECT, LVS_EX_LABELTIP, NM_DBLCLK, NM_RCLICK, NMHDR, NMLVDISPINFOW, NMLVKEYDOWN,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_DELETE, VK_DOWN, VK_F2, VK_F5, VK_RETURN, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DWLP_MSGRESULT, DestroyMenu, DialogBoxParamW, EndDialog, GWLP_USERDATA,
    GetClientRect, GetCursorPos, GetWindowLongPtrW, HICON, IDCANCEL, IDOK, IDYES, MB_ICONERROR, MB_ICONINFORMATION,
    MB_ICONWARNING, MB_OK, MB_YESNO, MF_GRAYED, MF_SEPARATOR, MF_STRING, PostMessageW, SendDlgItemMessageW,
    SendMessageW, SetWindowLongPtrW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WINDOW_LONG_PTR_INDEX, WM_APP,
    WM_COMMAND, WM_CONTEXTMENU, WM_GETMINMAXINFO, WM_INITDIALOG, WM_KEYDOWN, WM_NCDESTROY, WM_NOTIFY, WM_SIZE,
    WM_SYSKEYDOWN,
};
use windows::core::{PCWSTR, PWSTR};

use crate::dlg::{self, GROW_X, GROW_Y, Layout, MOVE_X, MOVE_Y};
use crate::history_dlg;
use crate::model::{ClipMeta, Kind, Limits};
use crate::res::{self, *};
use crate::store::Payload;
use crate::wide::to_wide;
use crate::{channel_dlg, foreground, limits_dlg, list, model, search, strings, tags_dlg};

/// The channels and their clips (newest first), their limits, and the
/// active channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub channels: Vec<(String, Vec<ClipMeta>)>,
    /// By channel; channel 0's are the settings.
    pub limits: Vec<Limits>,
    pub active: u32,
}

/// What the window asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A new channel after the last, with this name.
    NewChannel(String),
    RenameChannel(u32, String),
    DeleteChannel(u32),
    /// Swap two neighbouring channels.
    SwapChannels(u32, u32),
    SetActive(u32),
    /// A channel's clips in a new order, newest first.
    SetOrder(u32, Vec<i64>),
    /// A channel's limits (channel 0's are saved as the settings).
    SetLimits(u32, Limits),
    /// Move or copy a clip to a channel (None = a new one).
    MoveClip {
        id: i64,
        to: Option<u32>,
        copy: bool,
    },
    Delete(i64),
    Edit(i64),
    /// Paste into the window of another program that was in front last.
    Paste(i64),
    /// Put the clip on the clipboard (Copy in the preview).
    ToClipboard(i64),
    /// Store these clips' texts joined, oldest first, as a new clip of the
    /// channel. The ids are oldest first.
    Join(u32, Vec<i64>),
    /// Store a typed text as a new clip of the channel.
    NewClip(u32, String),
    /// Close the Organizer and open paste mode on the clip.
    OpenInPasteMode(i64),
}

/// The app's side.
pub trait Host {
    fn snapshot(&mut self) -> Snapshot;
    /// What clip `id` holds, for the preview.
    fn payload(&mut self, id: i64) -> Result<Payload, String>;
    fn act(&mut self, r: Request) -> Result<(), String>;
    /// Every clip's text and tags, for the Find box.
    fn search_texts(&mut self) -> Vec<(i64, String)>;
    /// The formats a clip holds, with their sizes (Properties).
    fn format_sizes(&mut self, id: i64) -> Result<Vec<(String, u64)>, String>;
}

/// Posted to the window when clips or channels changed.
const WM_ORG_REFRESH: u32 = WM_APP + 2;

/// Menu ids of the right-click menus that aren't buttons.
const CMD_SET_ACTIVE: i32 = 1;
const CMD_CH_UP: i32 = 2;
const CMD_CH_DOWN: i32 = 3;
const CMD_LIMITS: i32 = 4;
const CMD_NEW_CLIP: i32 = 5;
const CMD_JOIN: i32 = 6;
const CMD_OPEN_PM: i32 = 7;
const CMD_PROPERTIES: i32 = 8;

const LVM_GETSELECTEDCOUNT: u32 = 0x1000 + 50;
const EN_CHANGE: u32 = 0x0300;

/// Clip columns: position, clip, size, copied, from, tags.
const COL_WIDTHS: [i32; 6] = [44, 0, 64, 120, 96, 90];
const COL_CLIP: usize = 1;

/// Subclass ids of the two lists.
const SUB_CHANNELS: usize = 1;
const SUB_CLIPS: usize = 2;

const LB_ADDSTRING: u32 = 0x0180;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_SETCURSEL: u32 = 0x0186;
const LB_GETCURSEL: u32 = 0x0188;
const LBN_SELCHANGE: u32 = 1;
const LBN_DBLCLK: u32 = 2;

static OPEN: AtomicIsize = AtomicIsize::new(0);

struct Ctx<'a> {
    hinst: HINSTANCE,
    host: &'a mut dyn Host,
    snap: Snapshot,
    /// The channel whose clips are shown.
    channel: usize,
    /// The columns of the clips shown, as wide strings with a NUL.
    rows: Vec<[Vec<u16>; 6]>,
    /// The clip index (in the channel) of each row: all of them, or those
    /// the Find box matches.
    shown: Vec<usize>,
    /// The Find box's words; empty = every clip.
    terms: Vec<String>,
    /// Every clip's text in lower case, by id, read when a search starts and
    /// again after a refresh.
    hay: Option<std::collections::HashMap<i64, String>>,
    layout: Option<Layout>,
    /// A dialog of ours is open over the window: refresh afterwards.
    busy: bool,
    pending: bool,
    icons: Vec<HICON>,
}

impl Ctx<'_> {
    fn clips(&self) -> &[ClipMeta] {
        self.snap.channels.get(self.channel).map_or(&[], |(_, c)| c.as_slice())
    }
}

/// Brings the window to the front if it is open; returns whether it was.
pub fn focus_if_open() -> bool {
    let h = OPEN.load(Ordering::Relaxed);
    if h != 0 {
        foreground::bring_to_front(HWND(h as *mut _));
    }
    h != 0
}

/// Tells the open window that clips or channels changed.
pub fn notify() {
    let h = OPEN.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_ORG_REFRESH, WPARAM(0), LPARAM(0));
        }
    }
}

/// Shows the window, starting on the active channel. Modal: don't hold app
/// state borrowed across it.
pub fn show(hinst: HINSTANCE, host: &mut dyn Host) -> Result<(), String> {
    unsafe {
        let icc =
            INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES };
        let _ = InitCommonControlsEx(&icc);
    }
    let snap = host.snapshot();
    let channel = snap.active as usize;
    let mut ctx = Ctx {
        hinst,
        host,
        snap,
        channel,
        rows: Vec::new(),
        shown: Vec::new(),
        terms: Vec::new(),
        hay: None,
        layout: None,
        busy: false,
        pending: false,
        icons: Vec::new(),
    };
    let r = unsafe {
        DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_ORGANIZER),
            None,
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        )
    };
    OPEN.store(0, Ordering::Relaxed);
    dlg::destroy_icons(&mut ctx.icons);
    if r <= 0 {
        return Err(format!("cannot open the Organizer: {}", windows::core::Error::from_thread()));
    }
    Ok(())
}

fn clips_hwnd(hwnd: HWND) -> HWND {
    dlg::item(hwnd, IDC_ORG_CLIPS).unwrap_or_default()
}

fn lv(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(clips_hwnd(hwnd), msg, Some(WPARAM(w)), Some(LPARAM(l))) }.0
}

fn lb(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendDlgItemMessageW(hwnd, IDC_ORG_CHANNELS, msg, WPARAM(w), LPARAM(l)) }.0
}

fn init(hwnd: HWND, ctx: &mut Ctx) {
    let ex = (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as isize;
    lv(hwnd, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex);
    let titles = [
        strings::ORG_COL_POS,
        strings::HIS_COL_CLIP,
        strings::HIS_COL_SIZE,
        strings::HIS_COL_DATE,
        strings::HIS_COL_FROM,
        strings::ORG_COL_TAGS,
    ];
    for (i, title) in titles.iter().enumerate() {
        let mut t = to_wide(title);
        let col = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
            fmt: if i == 0 || i == 2 { LVCFMT_RIGHT } else { LVCFMT_LEFT },
            cx: 80,
            pszText: PWSTR(t.as_mut_ptr()),
            ..Default::default()
        };
        lv(hwnd, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
    }
    unsafe {
        if let Some(h) = dlg::item(hwnd, IDC_ORG_CHANNELS) {
            let _ = SetWindowSubclass(h, Some(key_proc), SUB_CHANNELS, hwnd.0 as usize);
        }
        let _ = SetWindowSubclass(clips_hwnd(hwnd), Some(key_proc), SUB_CLIPS, hwnd.0 as usize);
    }
    let mut items = vec![
        (IDC_ORG_CHANNELS, GROW_Y),
        (IDC_ORG_CLIPS, GROW_X | GROW_Y),
        (IDC_ORG_CLIPS_LABEL, GROW_X),
        (IDC_ORG_FIND_LABEL, MOVE_X),
        (IDC_ORG_FIND, MOVE_X),
        (IDC_ORG_STATUS, MOVE_Y | GROW_X),
    ];
    for id in [IDC_ORG_NEW, IDC_ORG_RENAME, IDC_ORG_DELETE_CHANNEL] {
        items.push((id, MOVE_Y));
    }
    for id in
        [IDOK.0, IDC_ORG_PASTE, IDC_ORG_EDIT, IDC_ORG_UP, IDC_ORG_DOWN, IDC_ORG_MOVE, IDC_ORG_COPY, IDC_ORG_DELETE]
    {
        items.push((id, MOVE_Y));
    }
    items.push((IDCANCEL.0, MOVE_X | MOVE_Y));
    ctx.layout = Some(Layout::new(hwnd, &items));
    dlg::set_text(hwnd, IDC_ORG_STATUS, strings::ORG_KEYS);
    fill_channels(hwnd, ctx);
    fill_clips(hwnd, ctx, ctx.clips().first().map(|c| c.id));
    fit_columns(hwnd);
    ctx.icons = dlg::set_icons(hwnd, ctx.hinst);
    dlg::to_front(hwnd);
}

/// The clip column takes the width the others leave.
fn fit_columns(hwnd: HWND) {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
    let px = |v: i32| v * dpi / 96;
    let mut r = Default::default();
    unsafe {
        let _ = GetClientRect(clips_hwnd(hwnd), &mut r);
    }
    let others: i32 = COL_WIDTHS.iter().map(|&w| px(w)).sum();
    for (i, &w) in COL_WIDTHS.iter().enumerate() {
        let w = if i == COL_CLIP { (r.right - others).max(px(120)) } else { px(w) };
        lv(hwnd, LVM_SETCOLUMNWIDTH, i, w as isize);
    }
}

fn fill_channels(hwnd: HWND, ctx: &mut Ctx) {
    ctx.channel = ctx.channel.min(ctx.snap.channels.len().saturating_sub(1));
    lb(hwnd, LB_RESETCONTENT, 0, 0);
    for (i, (name, clips)) in ctx.snap.channels.iter().enumerate() {
        let limits = ctx.snap.limits.get(i).copied().unwrap_or_default();
        let label = strings::org_channel_label(i as u32, name, clips.len(), i as u32 == ctx.snap.active, limits);
        let w = to_wide(&label);
        lb(hwnd, LB_ADDSTRING, 0, w.as_ptr() as isize);
    }
    lb(hwnd, LB_SETCURSEL, ctx.channel, 0);
    // Channel 0 holds the copies by default; it stays.
    dlg::enable(hwnd, IDC_ORG_DELETE_CHANNEL, ctx.channel > 0);
}

/// Which clips of the channel the Find box lets through, by index.
fn matching(ctx: &mut Ctx) -> Vec<usize> {
    let n = ctx.clips().len();
    if ctx.terms.is_empty() {
        return (0..n).collect();
    }
    if ctx.hay.is_none() {
        ctx.hay = Some(ctx.host.search_texts().into_iter().map(|(id, t)| (id, search::haystack(&t))).collect());
    }
    let hay = ctx.hay.as_ref().expect("just read");
    ctx.clips()
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            let text = hay.get(&c.id).map_or_else(|| search::haystack(&c.preview), Clone::clone);
            let extra = search::haystack(&format!("{}\n{}", c.tags, c.source_exe.as_deref().unwrap_or_default()));
            search::matches(&format!("{text}\n{extra}"), &ctx.terms)
        })
        .map(|(i, _)| i)
        .collect()
}

/// Shows the clips of `ctx.channel` that the Find box lets through,
/// selecting clip `select` if it is there.
fn fill_clips(hwnd: HWND, ctx: &mut Ctx, select: Option<i64>) {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    ctx.shown = matching(ctx);
    let clips = ctx.clips();
    ctx.rows = ctx
        .shown
        .iter()
        .map(|&i| (i, &clips[i]))
        .map(|(i, c)| {
            [
                wide(&strings::org_position(i + 1, c.fixed, c.expires_utc.is_some())),
                wide(&strings::history_label(c.kind, &c.preview)),
                wide(&list::human_size(c.size)),
                wide(&list::local_time(c.created_utc)),
                wide(c.source_exe.as_deref().unwrap_or_default()),
                wide(&c.tags),
            ]
        })
        .collect();
    lv(hwnd, LVM_SETITEMCOUNT, ctx.rows.len(), 0);
    unsafe {
        let _ = InvalidateRect(Some(clips_hwnd(hwnd)), None, true);
    }
    let name = ctx.snap.channels.get(ctx.channel).map_or("", |(n, _)| n.as_str());
    let (ch, total) = (ctx.channel as u32, ctx.clips().len());
    let label = if ctx.terms.is_empty() {
        strings::org_clips_label(ch, name, total)
    } else {
        strings::org_clips_label_found(ch, name, ctx.rows.len(), total)
    };
    dlg::set_text(hwnd, IDC_ORG_CLIPS_LABEL, &label);
    let at = select.and_then(|id| ctx.shown.iter().position(|&i| ctx.clips()[i].id == id));
    // With a search, the first match when the clip isn't among them.
    let at = at.or((!ctx.terms.is_empty() && !ctx.shown.is_empty()).then_some(0));
    select_row(hwnd, at);
    update_buttons(hwnd, ctx);
}

/// The Find box changed: filter again.
fn find_changed(hwnd: HWND, ctx: &mut Ctx) {
    let terms = search::terms(&dlg::raw_text(hwnd, IDC_ORG_FIND));
    if terms == ctx.terms {
        return;
    }
    ctx.terms = terms;
    let keep = selected(hwnd, ctx).map(|i| ctx.clips()[i].id);
    fill_clips(hwnd, ctx, keep);
}

/// Ctrl+A in the clip list.
fn select_all(hwnd: HWND) {
    let item = LVITEMW { state: LVIS_SELECTED, stateMask: LVIS_SELECTED, ..Default::default() };
    lv(hwnd, LVM_SETITEMSTATE, usize::MAX, &item as *const _ as isize);
}

fn select_row(hwnd: HWND, row: Option<usize>) {
    let sel = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
    let state = |i: isize, on: bool| {
        let item = LVITEMW {
            state: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(if on { sel } else { 0 }),
            stateMask: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(sel),
            ..Default::default()
        };
        lv(hwnd, LVM_SETITEMSTATE, i as usize, &item as *const _ as isize);
    };
    state(-1, false);
    if let Some(i) = row {
        state(i as isize, true);
        lv(hwnd, LVM_ENSUREVISIBLE, i, 0);
    }
}

/// The selected clips' indexes in the channel, newest first.
fn selected_all(hwnd: HWND, ctx: &Ctx) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = usize::MAX;
    loop {
        let i = lv(hwnd, LVM_GETNEXTITEM, at, LVNI_SELECTED as isize);
        let Ok(row) = usize::try_from(i) else { break };
        match ctx.shown.get(row) {
            Some(&c) if c < ctx.clips().len() => out.push(c),
            _ => break,
        }
        at = row;
    }
    out
}

/// The selected clip's index in the channel, when exactly one is selected.
fn selected(hwnd: HWND, ctx: &Ctx) -> Option<usize> {
    if lv(hwnd, LVM_GETSELECTEDCOUNT, 0, 0) != 1 {
        return None;
    }
    selected_all(hwnd, ctx).first().copied()
}

/// Two or more text clips are selected: Join can make one of them.
fn joinable(hwnd: HWND, ctx: &Ctx) -> Option<Vec<usize>> {
    let sel = selected_all(hwnd, ctx);
    (sel.len() >= 2 && sel.iter().all(|&i| ctx.clips()[i].kind == Kind::Text)).then_some(sel)
}

fn update_buttons(hwnd: HWND, ctx: &Ctx) {
    let sel = selected(hwnd, ctx);
    let n = ctx.clips().len();
    for id in [IDOK.0, IDC_ORG_PASTE, IDC_ORG_MOVE, IDC_ORG_COPY] {
        dlg::enable(hwnd, id, sel.is_some());
    }
    dlg::enable(hwnd, IDC_ORG_DELETE, !selected_all(hwnd, ctx).is_empty());
    let editable = sel.is_some_and(|i| matches!(ctx.clips()[i].kind, Kind::Text | Kind::Image));
    dlg::enable(hwnd, IDC_ORG_EDIT, editable);
    dlg::enable(hwnd, IDC_ORG_UP, sel.is_some_and(|i| i > 0));
    dlg::enable(hwnd, IDC_ORG_DOWN, sel.is_some_and(|i| i + 1 < n));
}

/// Takes a fresh snapshot and shows it, keeping the channel and the clip
/// selected (`select` instead, if given).
fn refresh(hwnd: HWND, ctx: &mut Ctx, select: Option<i64>) {
    let keep = select.or_else(|| selected(hwnd, ctx).map(|i| ctx.clips()[i].id));
    ctx.snap = ctx.host.snapshot();
    ctx.hay = None;
    fill_channels(hwnd, ctx);
    fill_clips(hwnd, ctx, keep);
}

fn message(hwnd: HWND, text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> i32 {
    dlg::message(hwnd, text, strings::ORG_TITLE, flags)
}

/// Runs a request; shows what went wrong, if anything. Returns whether it
/// was done.
fn act(hwnd: HWND, ctx: &mut Ctx, r: Request) -> bool {
    match ctx.host.act(r) {
        Ok(()) => true,
        Err(e) => {
            message(hwnd, &e, MB_OK | MB_ICONERROR);
            false
        }
    }
}

/// Runs `f` with the window marked busy (a dialog of ours is over it), then
/// does the refresh that waited.
fn modal<R>(hwnd: HWND, ctx: &mut Ctx, f: impl FnOnce(&mut Ctx) -> R) -> R {
    ctx.busy = true;
    let r = f(ctx);
    ctx.busy = false;
    if std::mem::take(&mut ctx.pending) {
        refresh(hwnd, ctx, None);
    }
    r
}

// Channels.

fn new_channel(hwnd: HWND, ctx: &mut Ctx) {
    let n = ctx.snap.channels.len() as u32;
    let hinst = ctx.hinst;
    let Some(name) =
        modal(hwnd, ctx, |_| tags_dlg::ask(hinst, strings::ORG_NEW_TITLE, &strings::org_new_prompt(n), ""))
    else {
        return;
    };
    if act(hwnd, ctx, Request::NewChannel(name)) {
        ctx.channel = n as usize;
        refresh(hwnd, ctx, None);
    }
}

fn rename_channel(hwnd: HWND, ctx: &mut Ctx) {
    let ch = ctx.channel as u32;
    let Some((name, _)) = ctx.snap.channels.get(ctx.channel).cloned() else { return };
    let hinst = ctx.hinst;
    let new =
        modal(hwnd, ctx, |_| tags_dlg::ask(hinst, strings::RENAME_TITLE, &strings::rename_prompt(ch, &name), &name));
    if let Some(n) = new
        && act(hwnd, ctx, Request::RenameChannel(ch, n))
    {
        refresh(hwnd, ctx, None);
    }
}

/// Alt+Enter: the channel's limits, then (asking first if they delete clips)
/// set them.
fn channel_limits(hwnd: HWND, ctx: &mut Ctx) {
    let ch = ctx.channel;
    let Some((name, clips)) = ctx.snap.channels.get(ch).cloned() else { return };
    let current = ctx.snap.limits.get(ch).copied().unwrap_or_default();
    let hinst = ctx.hinst;
    let prompt = strings::limits_prompt(ch as u32, &name);
    let note = if ch == 0 { strings::LIMITS_CHANNEL0 } else { strings::LIMITS_OTHER };
    let Some(new) = modal(hwnd, ctx, |_| limits_dlg::show(hinst, Some(hwnd), &prompt, note, current)) else {
        return;
    };
    if new == current {
        return;
    }
    let gone = model::over_limits(&clips, new, crate::worker::now_utc_ms());
    if gone > 0 {
        let text = strings::confirm_limits(gone, clips.len(), strings::THEN_SET_LIMITS);
        if message(hwnd, &text, MB_YESNO | MB_ICONWARNING) != IDYES.0 {
            return;
        }
    }
    if act(hwnd, ctx, Request::SetLimits(ch as u32, new)) {
        refresh(hwnd, ctx, None);
    }
}

fn delete_channel(hwnd: HWND, ctx: &mut Ctx) {
    let ch = ctx.channel;
    let Some((name, clips)) = ctx.snap.channels.get(ch) else { return };
    if ch == 0 {
        return;
    }
    let text = strings::org_delete_channel_prompt(ch as u32, name, clips.len());
    if modal(hwnd, ctx, |_| message(hwnd, &text, MB_YESNO | MB_ICONWARNING)) != IDYES.0 {
        return;
    }
    if act(hwnd, ctx, Request::DeleteChannel(ch as u32)) {
        ctx.channel = ch - 1;
        refresh(hwnd, ctx, None);
    }
}

/// Alt+Up / Alt+Down in the channel list. Channel 0 stays first.
fn move_channel(hwnd: HWND, ctx: &mut Ctx, up: bool) {
    let ch = ctx.channel;
    let other = if up { ch.wrapping_sub(1) } else { ch + 1 };
    if ch == 0 || other == 0 || other >= ctx.snap.channels.len() {
        return;
    }
    if act(hwnd, ctx, Request::SwapChannels(ch as u32, other as u32)) {
        ctx.channel = other;
        refresh(hwnd, ctx, None);
    }
}

fn set_active(hwnd: HWND, ctx: &mut Ctx) {
    if act(hwnd, ctx, Request::SetActive(ctx.channel as u32)) {
        refresh(hwnd, ctx, None);
    }
}

// Clips.

fn selected_id(hwnd: HWND, ctx: &Ctx) -> Option<i64> {
    selected(hwnd, ctx).map(|i| ctx.clips()[i].id)
}

/// Move up (`up`) or down within the channel: swaps it with its neighbour.
fn move_clip(hwnd: HWND, ctx: &mut Ctx, up: bool) {
    let Some(i) = selected(hwnd, ctx) else { return };
    let j = if up { i.wrapping_sub(1) } else { i + 1 };
    if j >= ctx.clips().len() {
        return;
    }
    let mut ids: Vec<i64> = ctx.clips().iter().map(|c| c.id).collect();
    let id = ids[i];
    ids.swap(i, j);
    if act(hwnd, ctx, Request::SetOrder(ctx.channel as u32, ids)) {
        refresh(hwnd, ctx, Some(id));
    }
}

/// Alt+X / Alt+C: move or copy the clip to a channel chosen in a list.
fn move_to(hwnd: HWND, ctx: &mut Ctx, copy: bool) {
    let Some(i) = selected(hwnd, ctx) else { return };
    let id = ctx.clips()[i].id;
    let mut labels: Vec<String> =
        ctx.snap.channels.iter().enumerate().map(|(n, (name, _))| strings::channel_label(n as u32, name)).collect();
    labels.push(strings::new_channel_label(labels.len() as u32));
    let name = ctx.snap.channels[ctx.channel].0.clone();
    let header = strings::pm_header(&name, i + 1, ctx.clips().len());
    let title = if copy { strings::CHOOSE_COPY_TITLE } else { strings::CHOOSE_MOVE_TITLE };
    let select = if labels.len() == 2 { 1 } else { (ctx.channel + 1) % (labels.len() - 1) };
    let hinst = ctx.hinst;
    let Some(chosen) =
        modal(hwnd, ctx, |_| channel_dlg::show(hinst, title, &strings::choose_prompt(&header, copy), &labels, select))
    else {
        return;
    };
    foreground::bring_to_front(hwnd);
    let to = (chosen + 1 < labels.len()).then_some(chosen as u32);
    if act(hwnd, ctx, Request::MoveClip { id, to, copy }) {
        // A moved clip leaves; the next one takes its row.
        let next =
            if copy { Some(id) } else { ctx.clips().get(i + 1).or(ctx.clips().get(i.wrapping_sub(1))).map(|c| c.id) };
        refresh(hwnd, ctx, next);
    }
}

/// Del: the selected clips; several only after asking.
fn delete_clip(hwnd: HWND, ctx: &mut Ctx) {
    let sel = selected_all(hwnd, ctx);
    let (Some(&first), Some(&last)) = (sel.first(), sel.last()) else { return };
    if sel.len() > 1 {
        let text = strings::org_delete_clips_prompt(sel.len());
        if modal(hwnd, ctx, |_| message(hwnd, &text, MB_YESNO | MB_ICONWARNING)) != IDYES.0 {
            return;
        }
    }
    let ids: Vec<i64> = sel.iter().map(|&i| ctx.clips()[i].id).collect();
    // The clip after the last one deleted takes its row, or the one before.
    let next = ctx.clips().get(last + 1).or(ctx.clips().get(first.wrapping_sub(1))).map(|c| c.id);
    for id in ids {
        if !act(hwnd, ctx, Request::Delete(id)) {
            break;
        }
    }
    refresh(hwnd, ctx, next);
}

/// Ctrl+J: the selected text clips, joined oldest first, as a new clip.
fn join_clips(hwnd: HWND, ctx: &mut Ctx) {
    let Some(sel) = joinable(hwnd, ctx) else {
        message(hwnd, strings::ORG_JOIN_TEXT_ONLY, MB_OK | MB_ICONWARNING);
        return;
    };
    let ids: Vec<i64> = sel.iter().rev().map(|&i| ctx.clips()[i].id).collect();
    if act(hwnd, ctx, Request::Join(ctx.channel as u32, ids)) {
        // The new clip arrives from the worker, and the window refreshes then.
        select_row(hwnd, None);
    }
}

/// Ctrl+N: a typed text as a new clip of the channel.
fn new_clip(hwnd: HWND, ctx: &mut Ctx) {
    let ch = ctx.channel as u32;
    let Some((name, _)) = ctx.snap.channels.get(ctx.channel) else { return };
    let prompt = strings::org_new_clip_prompt(ch, name);
    let hinst = ctx.hinst;
    let Some(text) = modal(hwnd, ctx, |_| tags_dlg::ask_lines(hinst, strings::ORG_NEW_CLIP_TITLE, &prompt, "")) else {
        return;
    };
    foreground::bring_to_front(hwnd);
    if text.is_empty() {
        message(hwnd, strings::ORG_EMPTY_CLIP, MB_OK | MB_ICONWARNING);
        return;
    }
    if act(hwnd, ctx, Request::NewClip(ch, text)) {
        select_row(hwnd, None);
    }
}

/// Ctrl+O: closes the window and opens paste mode on the clip.
fn open_in_paste_mode(hwnd: HWND, ctx: &mut Ctx) {
    let Some(id) = selected_id(hwnd, ctx) else { return };
    if act(hwnd, ctx, Request::OpenInPasteMode(id)) {
        unsafe {
            let _ = EndDialog(hwnd, 1);
        }
    }
}

/// Alt+Enter: what the clip is and holds.
fn properties(hwnd: HWND, ctx: &mut Ctx) {
    let Some(i) = selected(hwnd, ctx) else { return };
    let meta = ctx.clips()[i].clone();
    let formats = match ctx.host.format_sizes(meta.id) {
        Ok(f) => f,
        Err(e) => {
            message(hwnd, &e, MB_OK | MB_ICONERROR);
            return;
        }
    };
    let name = ctx.snap.channels[ctx.channel].0.clone();
    let expires = meta.expires_utc.filter(|_| !meta.fixed).map(list::local_time);
    let text = strings::clip_properties(
        ctx.channel as u32,
        &name,
        i + 1,
        &meta,
        &list::local_time(meta.created_utc),
        expires.as_deref(),
        &formats,
    );
    modal(hwnd, ctx, |_| message(hwnd, &text, MB_OK | MB_ICONINFORMATION));
}

fn edit_clip(hwnd: HWND, ctx: &mut Ctx) {
    if let Some(id) = selected_id(hwnd, ctx) {
        act(hwnd, ctx, Request::Edit(id));
    }
}

fn paste_clip(hwnd: HWND, ctx: &mut Ctx) {
    if let Some(id) = selected_id(hwnd, ctx) {
        act(hwnd, ctx, Request::Paste(id));
    }
}

fn preview(hwnd: HWND, ctx: &mut Ctx) {
    let Some(i) = selected(hwnd, ctx) else { return };
    let (id, kind) = (ctx.clips()[i].id, ctx.clips()[i].kind);
    let p = match ctx.host.payload(id) {
        Ok(p) => p,
        Err(e) => {
            message(hwnd, &e, MB_OK | MB_ICONERROR);
            return;
        }
    };
    let hinst = ctx.hinst;
    modal(hwnd, ctx, |ctx| {
        let host = &mut *ctx.host;
        let mut handler = |r: history_dlg::Request| match r {
            history_dlg::Request::Copy(_) => host.act(Request::ToClipboard(id)),
            _ => Ok(()),
        };
        crate::preview_dlg::show(hinst, hwnd, kind, &p, "", &mut handler);
    });
}

fn menu(hwnd: HWND, items: &[(i32, &str, bool)]) -> i32 {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        for &(id, text, on) in items {
            if id == 0 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            } else {
                let t = to_wide(text);
                let flags = if on { MF_STRING } else { MF_STRING | MF_GRAYED };
                let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(t.as_ptr()));
            }
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let id = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pt.x, pt.y, hwnd, None).0;
        let _ = DestroyMenu(menu);
        id
    }
}

fn channel_menu(hwnd: HWND, ctx: &mut Ctx) {
    let ch = ctx.channel;
    let n = ctx.snap.channels.len();
    let items = [
        (CMD_SET_ACTIVE, strings::ORG_MENU_SET_ACTIVE, ch as u32 != ctx.snap.active),
        (IDC_ORG_RENAME, strings::ORG_MENU_RENAME, true),
        (CMD_CH_UP, strings::ORG_MENU_UP, ch > 1),
        (CMD_CH_DOWN, strings::ORG_MENU_DOWN, ch > 0 && ch + 1 < n),
        (CMD_LIMITS, strings::ORG_MENU_LIMITS, true),
        (0, "", true),
        (IDC_ORG_DELETE_CHANNEL, strings::ORG_MENU_DELETE_CHANNEL, ch > 0),
        (0, "", true),
        (IDC_ORG_NEW, strings::ORG_MENU_NEW, true),
    ];
    match menu(hwnd, &items) {
        CMD_SET_ACTIVE => set_active(hwnd, ctx),
        CMD_CH_UP => move_channel(hwnd, ctx, true),
        CMD_CH_DOWN => move_channel(hwnd, ctx, false),
        CMD_LIMITS => channel_limits(hwnd, ctx),
        0 => {}
        id => on_command(hwnd, ctx, id, 0),
    }
}

fn clip_menu(hwnd: HWND, ctx: &mut Ctx) {
    let one = selected(hwnd, ctx);
    let any = !selected_all(hwnd, ctx).is_empty();
    let n = ctx.clips().len();
    let editable = one.is_some_and(|i| matches!(ctx.clips()[i].kind, Kind::Text | Kind::Image));
    let on = one.is_some();
    let items = [
        (IDOK.0, strings::HIS_MENU_PREVIEW, on),
        (IDC_ORG_PASTE, strings::HIS_MENU_PASTE, on),
        (IDC_ORG_EDIT, strings::ORG_MENU_EDIT, editable),
        (CMD_OPEN_PM, strings::ORG_MENU_OPEN_PM, on),
        (CMD_PROPERTIES, strings::ORG_MENU_PROPERTIES, on),
        (0, "", true),
        (IDC_ORG_UP, strings::ORG_MENU_UP, one.is_some_and(|i| i > 0)),
        (IDC_ORG_DOWN, strings::ORG_MENU_DOWN, one.is_some_and(|i| i + 1 < n)),
        (IDC_ORG_MOVE, strings::ORG_MENU_MOVE, on),
        (IDC_ORG_COPY, strings::ORG_MENU_COPY, on),
        (CMD_JOIN, strings::ORG_MENU_JOIN, joinable(hwnd, ctx).is_some()),
        (0, "", true),
        (CMD_NEW_CLIP, strings::ORG_MENU_NEW_CLIP, true),
        (IDC_ORG_DELETE, strings::HIS_MENU_DELETE, any),
    ];
    match menu(hwnd, &items) {
        0 => {}
        CMD_OPEN_PM => open_in_paste_mode(hwnd, ctx),
        CMD_PROPERTIES => properties(hwnd, ctx),
        CMD_JOIN => join_clips(hwnd, ctx),
        CMD_NEW_CLIP => new_clip(hwnd, ctx),
        id => on_command(hwnd, ctx, id, 0),
    }
}

fn find_focused(hwnd: HWND) -> bool {
    let f = unsafe { GetFocus() };
    dlg::item(hwnd, IDC_ORG_FIND).is_some_and(|h| h == f)
}

fn channels_focused(hwnd: HWND) -> bool {
    let f = unsafe { GetFocus() };
    dlg::item(hwnd, IDC_ORG_CHANNELS).is_some_and(|h| h == f)
}

fn on_command(hwnd: HWND, ctx: &mut Ctx, id: i32, code: u32) {
    match id {
        // Enter: in the channel list, make it active; in the Find box, go
        // to the clips; else preview.
        _ if id == IDOK.0 && channels_focused(hwnd) => set_active(hwnd, ctx),
        _ if id == IDOK.0 && find_focused(hwnd) => unsafe {
            let _ = SetFocus(Some(clips_hwnd(hwnd)));
        },
        _ if id == IDOK.0 => preview(hwnd, ctx),
        // Esc in a Find box with text clears it; otherwise it closes.
        _ if id == IDCANCEL.0 && find_focused(hwnd) && !dlg::raw_text(hwnd, IDC_ORG_FIND).is_empty() => {
            dlg::set_text(hwnd, IDC_ORG_FIND, "");
        }
        _ if id == IDCANCEL.0 => unsafe {
            let _ = EndDialog(hwnd, 1);
        },
        IDC_ORG_FIND if code == EN_CHANGE => find_changed(hwnd, ctx),
        IDC_ORG_CHANNELS if code == LBN_SELCHANGE => {
            let i = lb(hwnd, LB_GETCURSEL, 0, 0);
            if let Ok(i) = usize::try_from(i) {
                ctx.channel = i;
                dlg::enable(hwnd, IDC_ORG_DELETE_CHANNEL, i > 0);
                let first = ctx.clips().first().map(|c| c.id);
                fill_clips(hwnd, ctx, first);
            }
        }
        IDC_ORG_CHANNELS if code == LBN_DBLCLK => set_active(hwnd, ctx),
        IDC_ORG_NEW => new_channel(hwnd, ctx),
        IDC_ORG_RENAME => rename_channel(hwnd, ctx),
        IDC_ORG_DELETE_CHANNEL => delete_channel(hwnd, ctx),
        IDC_ORG_PASTE => paste_clip(hwnd, ctx),
        IDC_ORG_EDIT => edit_clip(hwnd, ctx),
        IDC_ORG_UP => move_clip(hwnd, ctx, true),
        IDC_ORG_DOWN => move_clip(hwnd, ctx, false),
        IDC_ORG_MOVE => move_to(hwnd, ctx, false),
        IDC_ORG_COPY => move_to(hwnd, ctx, true),
        IDC_ORG_DELETE => delete_clip(hwnd, ctx),
        _ => {}
    }
}

/// A key in either list; true if it was one of ours.
fn on_key(hwnd: HWND, ctx: &mut Ctx, list: usize, vk: u16, alt: bool) -> bool {
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    match (list, vk) {
        (_, 0x4E) if ctrl && shift && !alt => new_channel(hwnd, ctx),
        (_, 0x4E) if ctrl && !alt => new_clip(hwnd, ctx),
        (_, 0x46) if ctrl && !alt => unsafe {
            if let Some(h) = dlg::item(hwnd, IDC_ORG_FIND) {
                let _ = SetFocus(Some(h));
                SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
        },
        (_, _) if vk == VK_F5.0 && !alt => refresh(hwnd, ctx, None),
        (SUB_CHANNELS, _) if alt && vk == VK_UP.0 => move_channel(hwnd, ctx, true),
        (SUB_CHANNELS, _) if alt && vk == VK_DOWN.0 => move_channel(hwnd, ctx, false),
        (SUB_CHANNELS, _) if vk == VK_F2.0 && !alt => rename_channel(hwnd, ctx),
        (SUB_CHANNELS, _) if vk == VK_DELETE.0 && !alt => delete_channel(hwnd, ctx),
        (SUB_CHANNELS, _) if alt && vk == VK_RETURN.0 => channel_limits(hwnd, ctx),
        (SUB_CLIPS, _) if alt && vk == VK_UP.0 => move_clip(hwnd, ctx, true),
        (SUB_CLIPS, _) if alt && vk == VK_DOWN.0 => move_clip(hwnd, ctx, false),
        (SUB_CLIPS, 0x58) if alt => move_to(hwnd, ctx, false),
        (SUB_CLIPS, 0x43) if alt => move_to(hwnd, ctx, true),
        (SUB_CLIPS, 0x48) if ctrl && !alt => edit_clip(hwnd, ctx),
        (SUB_CLIPS, 0x4A) if ctrl && !alt => join_clips(hwnd, ctx),
        (SUB_CLIPS, 0x4F) if ctrl && !alt => open_in_paste_mode(hwnd, ctx),
        (SUB_CLIPS, 0x41) if ctrl && !alt => select_all(hwnd),
        (SUB_CLIPS, _) if alt && vk == VK_RETURN.0 => properties(hwnd, ctx),
        (SUB_CLIPS, _) if vk == VK_SPACE.0 && !alt && !ctrl => paste_clip(hwnd, ctx),
        (SUB_CLIPS, _) if vk == VK_DELETE.0 && !alt => delete_clip(hwnd, ctx),
        _ => return false,
    }
    true
}

fn on_notify(hwnd: HWND, ctx: &mut Ctx, lparam: LPARAM) -> isize {
    let hdr = unsafe { &*(lparam.0 as *const NMHDR) };
    if hdr.idFrom != IDC_ORG_CLIPS as usize {
        return 0;
    }
    match hdr.code {
        LVN_GETDISPINFOW => {
            let di = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
            let item = &mut di.item;
            if item.mask & LVIF_TEXT == LVIF_TEXT
                && let Some(row) = ctx.rows.get(item.iItem as usize)
                && let Some(text) = row.get(item.iSubItem as usize)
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
        LVN_ITEMCHANGED => update_buttons(hwnd, ctx),
        LVN_KEYDOWN => {
            // Keys with Alt come as WM_SYSKEYDOWN to the subclass instead.
            let _ = unsafe { &*(lparam.0 as *const NMLVKEYDOWN) };
        }
        NM_DBLCLK => preview(hwnd, ctx),
        NM_RCLICK => clip_menu(hwnd, ctx),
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
            let _ = SetFocus(Some(clips_hwnd(hwnd)));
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
            WM_CONTEXTMENU => {
                if dlg::item(hwnd, IDC_ORG_CHANNELS).is_some_and(|h| h.0 as usize == wparam.0) {
                    channel_menu(hwnd, ctx);
                    return 1;
                }
                0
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
            WM_ORG_REFRESH => {
                if ctx.busy {
                    ctx.pending = true;
                } else {
                    refresh(hwnd, ctx, None);
                }
                1
            }
            _ => 0,
        }
    }
}

/// Both lists: the keys of `on_key`, Alt ones included.
unsafe extern "system" fn key_proc(
    h: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    dlg_hwnd: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        let dlg_hwnd = HWND(dlg_hwnd as *mut _);
        let ctx = unsafe { GetWindowLongPtrW(dlg_hwnd, GWLP_USERDATA) } as *mut Ctx;
        // Alt+X and Alt+C open a dialog: drop their WM_SYSCHAR first, or its
        // loop gets it (and beeps).
        if msg == WM_SYSKEYDOWN
            && ((id == SUB_CLIPS && matches!(wparam.0, 0x43 | 0x58 | 0x0D)) || (id == SUB_CHANNELS && wparam.0 == 0x0D))
        {
            dlg::drop_syschar(h);
        }
        if !ctx.is_null() && on_key(dlg_hwnd, unsafe { &mut *ctx }, id, wparam.0 as u16, msg == WM_SYSKEYDOWN) {
            return LRESULT(0);
        }
    }
    if msg == WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(h, Some(key_proc), id);
        }
    }
    unsafe { DefSubclassProc(h, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Hash;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{CreateDialogParamW, DestroyWindow};

    fn meta(id: i64, channel: u32, text: &str) -> ClipMeta {
        ClipMeta {
            id,
            channel,
            created_utc: 1000 * id,
            kind: Kind::Text,
            size: 10,
            preview: text.into(),
            fixed: false,
            tags: String::new(),
            hash: Hash::default(),
            source_exe: None,
            expires_utc: None,
        }
    }

    /// The app's side for the test: applies the requests to its snapshot.
    struct Fake {
        snap: Snapshot,
        log: Vec<Request>,
    }

    impl Host for Fake {
        fn snapshot(&mut self) -> Snapshot {
            self.snap.clone()
        }
        fn payload(&mut self, _: i64) -> Result<Payload, String> {
            Err("none".into())
        }
        fn search_texts(&mut self) -> Vec<(i64, String)> {
            self.snap
                .channels
                .iter()
                .flat_map(|(_, c)| c.iter().map(|m| (m.id, format!("full {}", m.preview))))
                .collect()
        }
        fn format_sizes(&mut self, _: i64) -> Result<Vec<(String, u64)>, String> {
            Ok(vec![])
        }
        fn act(&mut self, r: Request) -> Result<(), String> {
            match &r {
                Request::SetOrder(ch, ids) => {
                    crate::model::sort_by_ids(&mut self.snap.channels[*ch as usize].1, ids);
                }
                Request::Delete(id) => {
                    for (_, c) in &mut self.snap.channels {
                        c.retain(|m| m.id != *id);
                    }
                }
                Request::SwapChannels(a, b) => self.snap.channels.swap(*a as usize, *b as usize),
                _ => {}
            }
            self.log.push(r);
            Ok(())
        }
    }

    /// Creates the window from the embedded template (hidden): it shows the
    /// active channel, moves a clip down, deletes one and swaps channels.
    #[test]
    fn organizes() {
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap().0);
        let mut fake = Fake {
            snap: Snapshot {
                channels: vec![
                    ("Default".into(), vec![meta(3, 0, "c"), meta(2, 0, "b"), meta(1, 0, "a")]),
                    ("one".into(), vec![meta(4, 1, "x")]),
                    ("two".into(), vec![]),
                ],
                limits: vec![],
                active: 0,
            },
            log: Vec::new(),
        };
        let snap = fake.snap.clone();
        let mut ctx = Ctx {
            hinst,
            host: &mut fake,
            snap,
            channel: 0,
            rows: Vec::new(),
            shown: Vec::new(),
            terms: Vec::new(),
            hay: None,
            layout: None,
            busy: false,
            pending: false,
            icons: Vec::new(),
        };
        let hwnd = unsafe {
            CreateDialogParamW(
                Some(hinst),
                res::int_resource(IDD_ORGANIZER),
                None,
                Some(dlg_proc),
                LPARAM(&mut ctx as *mut Ctx as isize),
            )
        }
        .expect("the dialog template is embedded");
        let ids = |ctx: &Ctx| ctx.clips().iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(&ctx), [3, 2, 1]);
        assert_eq!(selected(hwnd, &ctx), Some(0));
        // Move the newest clip down: it stays selected.
        move_clip(hwnd, &mut ctx, false);
        assert_eq!(ids(&ctx), [2, 3, 1]);
        assert_eq!(selected(hwnd, &ctx), Some(1));
        // Delete it: the next one is selected.
        delete_clip(hwnd, &mut ctx);
        assert_eq!(ids(&ctx), [2, 1]);
        assert_eq!(selected_id(hwnd, &ctx), Some(1));
        // Channels: 0 stays first; 1 and 2 swap.
        ctx.channel = 1;
        move_channel(hwnd, &mut ctx, true);
        assert_eq!(ctx.channel, 1, "channel 0 stays first");
        move_channel(hwnd, &mut ctx, false);
        assert_eq!((ctx.channel, ctx.snap.channels[2].0.as_str()), (2, "one"));
        assert_eq!(ids(&ctx), [4]);
        assert!(dlg::raw_text(hwnd, IDC_ORG_CLIPS_LABEL).contains("one"));
        // Back to channel 0 ("b", "a"): Find filters on the full text.
        ctx.channel = 0;
        fill_clips(hwnd, &mut ctx, None);
        dlg::set_text(hwnd, IDC_ORG_FIND, "FULL a");
        find_changed(hwnd, &mut ctx);
        assert_eq!(ctx.shown, [1]);
        assert_eq!(selected_id(hwnd, &ctx), Some(1));
        assert!(dlg::raw_text(hwnd, IDC_ORG_CLIPS_LABEL).contains("1 of 2 clips"));
        dlg::set_text(hwnd, IDC_ORG_FIND, "");
        find_changed(hwnd, &mut ctx);
        assert_eq!(ctx.shown, [0, 1]);
        // Several selected: one-clip commands are off, Join takes them oldest first.
        select_all(hwnd);
        assert_eq!(selected_all(hwnd, &ctx), [0, 1]);
        assert_eq!(selected(hwnd, &ctx), None);
        assert!(!dlg::is_enabled(hwnd, IDC_ORG_PASTE));
        join_clips(hwnd, &mut ctx);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        OPEN.store(0, Ordering::Relaxed);
        dlg::destroy_icons(&mut ctx.icons);
        drop(ctx);
        assert_eq!(
            fake.log,
            [
                Request::SetOrder(0, vec![2, 3, 1]),
                Request::Delete(3),
                Request::SwapChannels(1, 2),
                Request::Join(0, vec![1, 2])
            ]
        );
    }
}
