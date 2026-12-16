//! The hidden app window and its message loop. All app state lives on this
//! (the UI) thread.
//!
//! The window is a hidden top-level `WS_POPUP`, not message-only: message-only
//! windows don't receive the TaskbarCreated broadcast.
//!
//! State is in a thread-local `RefCell`. Menus and dialogs run modal loops that
//! call back into `wndproc`, so a borrow is never held across one of them.
//!
//! Capture (PLAN.md §4): `WM_CLIPBOARDUPDATE` (re)starts a short timer, so a
//! burst of changes is read once, in its final state. The worker thread reads
//! and stores the clip and reports back with `WM_APP_WORKER`.
//!
//! Paste mode (PLAN.md §1.2, §5.4): the keyboard hook posts `WM_APP_HOOK`.
//! Browsing never touches the clipboard; the chosen clip is written once, when
//! Ctrl is released, and only if the clipboard doesn't already hold it (in
//! the same paste format). The Tags dialog and the Common Formats window run
//! modal loops, so they are opened after the app state is released
//! (`Deferred`).
//!
//! Settings (PLAN.md §6): loaded at start, from the Settings dialog, and again
//! whenever the file changes (a timer compares its time stamp). A file with an
//! error is not applied: the settings in effect stay, and a toast names the line.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener};
use windows::Win32::System::Diagnostics::Debug::Beep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_CONTROL};
use windows::Win32::UI::Shell::{NIN_SELECT, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetMessageW, KillTimer, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SW_SHOWNORMAL, SetTimer, TranslateMessage, WM_APP, WM_CLIPBOARDUPDATE, WM_CLOSE,
    WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_TOOLWINDOW,
    WS_POPUP, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::{Error, PCWSTR, w};

use crate::clipboard::{self, Offered};
use crate::formats::Format;
use crate::formats_dlg::{self, Choice as FormatChoice};
use crate::hook::{self, EV_KEY, EV_RELEASE, EV_TRIGGER, Hook};
use crate::imaging::{self, Pixels};
use crate::model::{self, ClipMeta, DEFAULT_CHANNEL, Kind};
use crate::pastemode::{Action, Effect, Entry, Outcome, PasteMode, Step, View, key_for_vk};
use crate::paths::{Mode, Paths};
use crate::popup::{self, Anchor, Block, Item, Popup};
use crate::settings::{self, Settings, Stamp};
use crate::settings_dlg::{self, Choice};
use crate::store::Store;
use crate::tray::{Command, MenuState, Tray};
use crate::wide::to_wide;
use crate::worker::{self, Event, Worker};
use crate::{about, capture, caret, dlog, foreground, paste, startup, strings, tags_dlg};

pub const CLASS_NAME: PCWSTR = w!("clipjump-rs.main");
pub const WM_APP_TRAY: u32 = WM_APP + 1;
/// Posted by a second instance before it exits.
pub const WM_APP_ANOTHER_INSTANCE: u32 = WM_APP + 2;
/// Posted by the worker when it has events.
const WM_APP_WORKER: u32 = WM_APP + 3;
/// Posted by the keyboard hook; wParam is a `hook::EV_*` code.
const WM_APP_HOOK: u32 = WM_APP + 4;

/// `NIN_SELECT | NINF_KEY`: Enter or Space on the focused tray icon.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

const TIMER_TRAY_RETRY: usize = 1;
const TRAY_RETRY_MS: u32 = 1000;
/// About two minutes; TaskbarCreated covers anything later.
const TRAY_RETRY_MAX: u32 = 120;
const TIMER_CAPTURE: usize = 2;
/// Debounce for clipboard changes (PLAN.md §4).
const CAPTURE_DELAY_MS: u32 = 60;
const TIMER_TOAST: usize = 3;
const TOAST_MS: u32 = 600;
const ERROR_TOAST_MS: u32 = 4000;
/// While paste mode is open: checks that Ctrl is still down, in case the hook
/// missed its release (secure desktop, hook removed).
const TIMER_PM_POLL: usize = 4;
const PM_POLL_MS: u32 = 100;
/// Checks that the keyboard hook is still installed (PLAN.md §7).
const TIMER_WATCHDOG: usize = 5;
const WATCHDOG_MS: u32 = 2000;
/// Input this much newer than the hook's last event, with the mouse still,
/// means the hook missed keys.
const WATCHDOG_LAG_MS: i32 = 500;
const WATCHDOG_MIN_INTERVAL_MS: u32 = 10_000;
/// Checks whether the settings file was changed (PLAN.md §4: a timer instead
/// of a watcher thread).
const TIMER_SETTINGS_POLL: usize = 6;
const SETTINGS_POLL_MS: u32 = 2000;
/// `preview_delay_ms`: shows the paste-mode preview late.
const TIMER_PREVIEW_DELAY: usize = 7;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

/// Watches for input that the keyboard hook didn't see.
#[derive(Default)]
struct Watchdog {
    cursor: POINT,
    last_input: u32,
    last_reinstall: Option<u32>,
}

struct App {
    hinst: HINSTANCE,
    paths: Paths,
    tray: Tray,
    tray_retries: u32,
    about_open: bool,
    settings: Settings,
    /// The settings file as last read or written, to notice changes.
    settings_stamp: Stamp,
    /// Off after "Disable" in the tray menu: nothing is recorded and the
    /// trigger passes through.
    enabled: bool,
    channel_name: String,
    /// Channel 0, newest first.
    clips: Vec<ClipMeta>,
    toast: Option<Popup>,
    preview: Option<Popup>,
    listening: bool,
    session_notify: bool,
    locked: bool,
    pm: PasteMode,
    /// Where this paste mode's preview goes, fixed when it opens.
    pm_anchor: Anchor,
    /// The latest view, and whether the preview is showing yet
    /// (`preview_delay_ms`).
    pm_view: Option<View>,
    pm_shown: bool,
    /// The clipboard sequence number at which the clipboard was last known to
    /// hold a recorded clip (`synced_clip`) or nothing. Any other sequence
    /// number means it holds something unrecorded.
    synced_seq: u32,
    synced_clip: Option<i64>,
    /// The paste format `synced_clip` was written in (None = as copied).
    synced_format: Option<Format>,
    /// What the Common Formats window remembers.
    chooser: formats_dlg::Memory,
    /// The Tags dialog or the Common Formats window is open.
    modal: bool,
    /// Read-only connection for loading clips to paste, opened when first needed.
    reader: Option<Store>,
    /// The decoded thumbnail of the image clip previewed last (None if it
    /// couldn't be loaded), so moving back and forth doesn't decode it again.
    thumb: Option<(i64, Option<Pixels>)>,
    watchdog: Watchdog,
    // Stopped before the worker, so no key reaches a half-closed app.
    hook: Option<Hook>,
    fg_watch: Option<foreground::Watch>,
    // Last: dropping it waits briefly for the thread to stop.
    worker: Worker,
}

/// A dialog to open once the app state is no longer borrowed. `target` is the
/// window that was in front, which gets the foreground back afterwards.
enum Deferred {
    /// T: ask for the tags of clip `id`.
    Tag { id: i64, header: String, tags: String, target: HWND },
    /// Released with Common Formats: choose a format for clip `id`'s text.
    Choose { id: i64, text: String, pop: bool, target: HWND },
}

impl App {
    fn update_tip(&mut self) {
        let tip = if self.enabled {
            strings::tray_tip(&self.channel_name, self.clips.len())
        } else {
            strings::tray_tip_disabled(&self.channel_name, self.clips.len())
        };
        self.tray.set_tip(tip);
    }

    fn show_toast(&mut self, hwnd: HWND, text: &str, ms: u32) {
        let Some(toast) = self.toast.as_mut() else { return };
        toast.show_text(text, cursor_pos());
        unsafe { SetTimer(Some(hwnd), TIMER_TOAST, ms, None) };
    }

    /// Accepts a sequence number reported for the clipboard, unless a newer
    /// one is already known (events can arrive after our own write).
    fn sync(&mut self, seq: u32, clip: Option<i64>) {
        if self.synced_seq == 0 || seq.wrapping_sub(self.synced_seq) as i32 >= 0 {
            self.synced_seq = seq;
            self.synced_clip = clip;
            self.synced_format = None;
        }
    }

    fn on_hook(&mut self, hwnd: HWND, ev: usize, arg: isize) -> Option<Deferred> {
        match ev {
            EV_TRIGGER => {
                self.pm.abort();
                // Something unrecorded, unless there is nothing to paste at all.
                let live = clipboard::sequence_number() != self.synced_seq && clipboard::offered() != Offered::Nothing;
                let view = self.pm.start(self.clips.len(), live);
                dlog!("paste mode: open on {:?} of {} clips", view.entry, self.clips.len());
                self.pm_anchor = self.preview_anchor();
                let delay = self.settings.preview_delay_ms;
                self.pm_shown = delay == 0;
                self.present(view);
                unsafe {
                    SetTimer(Some(hwnd), TIMER_PM_POLL, PM_POLL_MS, None);
                    if delay > 0 {
                        SetTimer(Some(hwnd), TIMER_PREVIEW_DELAY, delay, None);
                    }
                }
                None
            }
            EV_KEY => {
                let key = key_for_vk(arg as u32, self.settings.trigger.vk)?;
                let step = self.pm.key(key)?;
                self.on_step(hwnd, step)
            }
            EV_RELEASE => {
                if !self.pm.is_active() {
                    return None;
                }
                let outcome = self.pm.release(arg != 0);
                self.end_pm(hwnd);
                dlog!("paste mode: {outcome:?}");
                self.commit(hwnd, outcome)
            }
            _ => None,
        }
    }

    /// Carries out what a paste-mode key does and shows the new view.
    fn on_step(&mut self, hwnd: HWND, step: Step) -> Option<Deferred> {
        let mut view = step.view;
        let mut deferred = None;
        if step.effect != Effect::None {
            dlog!("paste mode: {:?}", step.effect);
        }
        match step.effect {
            Effect::None => {}
            Effect::ToggleFixed(i) => {
                if let Some(c) = self.clips.get_mut(i) {
                    c.fixed = !c.fixed;
                    self.worker.set_fixed(c.id, c.fixed);
                }
            }
            Effect::MoveToFirst(i) => {
                if let Some(id) = self.clips.get(i).map(|c| c.id) {
                    let clips = std::mem::take(&mut self.clips);
                    self.clips = model::move_to_front(clips, i, |c| c.fixed);
                    self.worker.move_to_front(id);
                    if let Some(at) = self.clips.iter().position(|c| c.id == id) {
                        view = self.pm.select(at).or(view);
                    }
                }
            }
            // Multi-paste: Ctrl is still held, unless it went up just now.
            Effect::Paste(outcome) => self.paste_outcome(hwnd, outcome, hook::is_active()),
            Effect::ToSystem(i) => {
                self.closed_by_key(hwnd);
                self.clip_to_clipboard(hwnd, i);
            }
            Effect::Export(i) => {
                self.closed_by_key(hwnd);
                self.export(hwnd, i);
            }
            Effect::Tag(i) => {
                self.closed_by_key(hwnd);
                deferred = self.tag_request(hwnd, i);
            }
        }
        if let Some(v) = view {
            self.present(v);
        }
        deferred
    }

    /// S, E or T closed paste mode while Ctrl is still down.
    fn closed_by_key(&mut self, hwnd: HWND) {
        hook::set_idle();
        self.end_pm(hwnd);
    }

    /// Closes paste mode without acting (Ctrl release missed, session locked).
    fn abort_pm(&mut self, hwnd: HWND, why: &str) {
        hook::set_idle();
        if self.pm.abort() {
            dlog!("paste mode: cancelled ({why})");
            self.end_pm(hwnd);
            self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS);
        }
    }

    fn end_pm(&mut self, hwnd: HWND) {
        self.pm_view = None;
        self.pm_shown = false;
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_PM_POLL);
            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_DELAY);
            // Worker events were held back while paste mode was open.
            let _ = PostMessageW(Some(hwnd), WM_APP_WORKER, WPARAM(0), LPARAM(0));
        }
        if let Some(p) = &self.preview {
            p.hide();
        }
    }

    /// Where the preview goes, per `preview_anchor`.
    fn preview_anchor(&self) -> Anchor {
        let s = &self.settings;
        match s.preview_anchor {
            settings::Anchor::Mouse => Anchor::Mouse(cursor_pos()),
            settings::Anchor::Caret => caret::rect().map_or_else(|| Anchor::Mouse(cursor_pos()), Anchor::Caret),
            settings::Anchor::Fixed => Anchor::Fixed(POINT { x: s.preview_x, y: s.preview_y }),
        }
    }

    /// Shows a view, or keeps it for when the preview delay is over.
    fn present(&mut self, v: View) {
        self.pm_view = Some(v);
        if self.pm_shown {
            self.show_preview(v);
        }
    }

    fn show_preview(&mut self, v: View) {
        let anchor = self.pm_anchor;
        if v.help {
            let items = [
                Item::Text(Block { text: strings::PM_HELP_TITLE, color: popup::ACCENT, bold: true }),
                Item::Text(Block::plain(strings::PM_HELP)),
            ];
            if let Some(p) = self.preview.as_mut() {
                p.show(&items, anchor);
            }
            return;
        }
        let n = self.clips.len();
        let format_name = v.format.map(Format::name);
        let mut image = None;
        let mut details = None;
        let mut note = None;
        let (header, body) = match v.entry {
            None => (strings::pm_header(&self.channel_name, 0, 0), strings::PM_EMPTY.to_string()),
            Some(Entry::Live) => {
                let what = match clipboard::offered() {
                    Offered::Nothing => None,
                    Offered::Text => Some(strings::PM_LIVE_TEXT),
                    Offered::Image => Some(strings::PM_LIVE_IMAGE),
                    Offered::Files => Some(strings::PM_LIVE_FILES),
                    Offered::Other => Some(strings::PM_LIVE_OTHER),
                };
                let body = what.map_or_else(|| strings::PM_LIVE_EMPTY.to_string(), strings::pm_live_body);
                details = strings::pm_details(false, "", format_name);
                if v.format.is_some() {
                    note = Some(strings::PM_FORMAT_LIVE);
                }
                (strings::pm_header_live(&self.channel_name), body)
            }
            Some(Entry::Clip(i)) => {
                let (id, kind, preview, fixed, tags) = match self.clips.get(i) {
                    Some(c) => (c.id, c.kind, c.preview.clone(), c.fixed, c.tags.clone()),
                    None => (0, Kind::Text, String::new(), false, String::new()),
                };
                details = strings::pm_details(fixed, &tags, format_name);
                note = match v.format {
                    None => None,
                    Some(_) if kind != Kind::Text => Some(strings::PM_FORMAT_TEXT_ONLY),
                    Some(Format::Common) if v.multi => Some(strings::PM_FORMAT_MULTI),
                    Some(Format::Common) => Some(strings::PM_FORMAT_CHOOSE),
                    Some(_) => None,
                };
                let body = match kind {
                    // The size line goes under the picture.
                    Kind::Image => {
                        image = Some(id);
                        preview
                    }
                    _ => {
                        let more = preview.chars().count() >= capture::PREVIEW_CHARS;
                        let shown = match v.format {
                            Some(f) if kind == Kind::Text && f.previewable() => f.apply(&preview, "", ""),
                            _ => preview,
                        };
                        strings::preview_body(&shown, more)
                    }
                };
                (strings::pm_header(&self.channel_name, i + 1, n), body)
            }
        };
        if let Some(id) = image {
            self.load_thumb(id);
        }
        let picture = match (image, &self.thumb) {
            (Some(id), Some((tid, Some(px)))) if *tid == id => Some(Item::Image(px)),
            _ => None,
        };
        let dim = |text| Item::Text(Block { text, color: popup::DIM, bold: false });
        let mut items = Vec::with_capacity(8);
        let titled;
        let hint;
        match v.action {
            Action::Paste => {
                items.push(Item::Text(Block { text: &header, color: popup::ACCENT, bold: true }));
                if let Some(d) = &details {
                    items.push(dim(d));
                }
                items.extend(picture);
                let color = if image.is_some() { popup::DIM } else { popup::FG };
                items.push(Item::Text(Block { text: &body, color, bold: false }));
                items.extend(note.map(dim));
                if v.backwards {
                    items.push(dim(strings::PM_BACKWARDS));
                }
                if v.multi {
                    items.push(dim(strings::PM_MULTI));
                }
            }
            Action::Cancel | Action::Delete => {
                let cancel = v.action == Action::Cancel;
                let (title, color) = if cancel {
                    (strings::PM_CANCEL_TITLE, popup::ACCENT_CANCEL)
                } else {
                    (strings::PM_DELETE_TITLE, popup::ACCENT_DELETE)
                };
                titled = format!("{title} \u{00B7} {header}");
                hint = match (cancel, v.can_delete) {
                    (true, true) => format!("{}\n{}", strings::PM_CANCEL_HINT, strings::PM_CANCEL_NEXT),
                    (true, false) => strings::PM_CANCEL_HINT.to_string(),
                    (false, _) => format!("{}\n{}", strings::PM_DELETE_HINT, strings::PM_DELETE_NEXT),
                };
                items.push(Item::Text(Block { text: &titled, color, bold: true }));
                items.push(Item::Text(Block::plain(&hint)));
                if v.entry.is_some() {
                    items.extend(picture);
                    items.push(dim(&body));
                }
            }
        }
        if let Some(p) = self.preview.as_mut() {
            p.show(&items, anchor);
        }
    }

    /// Makes `self.thumb` hold clip `id`'s thumbnail, loading it if needed.
    fn load_thumb(&mut self, id: i64) {
        if matches!(self.thumb, Some((tid, _)) if tid == id) {
            return;
        }
        let px = self.reader().and_then(|r| {
            let png = r.thumb(id).map_err(|e| e.to_string())?.ok_or("no picture stored")?;
            imaging::decode(&png)
        });
        self.thumb = Some((id, px.inspect_err(|e| dlog!("preview of clip {id}: {e}")).ok()));
    }

    /// The read-only connection, opened when first needed.
    fn reader(&mut self) -> Result<&Store, String> {
        if self.reader.is_none() {
            let r = Store::open_read_only(&self.paths.db_file()).map_err(|e| format!("cannot read the clips: {e}"))?;
            self.reader = Some(r);
        }
        Ok(self.reader.as_ref().expect("just opened"))
    }

    fn commit(&mut self, hwnd: HWND, outcome: Outcome) -> Option<Deferred> {
        match outcome {
            Outcome::Nothing | Outcome::Closed => {}
            Outcome::Cancelled => self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS),
            Outcome::Delete { index } => {
                self.delete_at(index);
                self.show_toast(hwnd, strings::TOAST_DELETED, TOAST_MS);
            }
            // Common Formats on a text clip: choose the format now, unless
            // one of our dialogs is already open (then paste it as it is).
            Outcome::Paste { index, pop, format: Some(Format::Common) }
                if !self.modal && self.clips.get(index).is_some_and(|c| c.kind == Kind::Text) =>
            {
                let id = self.clips[index].id;
                match self.clip_payload(id) {
                    Ok(p) => {
                        let target = unsafe { GetForegroundWindow() };
                        return Some(Deferred::Choose { id, text: p.text.unwrap_or_default(), pop, target });
                    }
                    Err(e) => {
                        dlog!("paste: {e}");
                        self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
                    }
                }
            }
            o => self.paste_outcome(hwnd, o, false),
        }
        None
    }

    /// Pastes for `Outcome::Paste` or `PasteLive`. `ctrl_down`: the user
    /// still holds Ctrl (multi-paste).
    fn paste_outcome(&mut self, hwnd: HWND, outcome: Outcome, ctrl_down: bool) {
        match outcome {
            Outcome::PasteLive => self.send_paste(hwnd, ctrl_down),
            Outcome::Paste { index, pop, format } => {
                let Some(c) = self.clips.get(index) else { return };
                let id = c.id;
                // Formats change text only, and Common Formats isn't a format
                // of its own (it pastes as it is during multi-paste).
                let format = format.filter(|&f| c.kind == Kind::Text && f != Format::Common);
                if let Err(e) = self.put_on_clipboard(hwnd, id, format) {
                    dlog!("paste: {e}");
                    self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
                    return;
                }
                self.send_paste(hwnd, ctrl_down);
                if pop {
                    self.delete_at(index);
                }
            }
            _ => {}
        }
    }

    fn send_paste(&mut self, hwnd: HWND, ctrl_down: bool) {
        if let Err(e) = paste::send_ctrl_v(ctrl_down) {
            dlog!("paste: {e}");
            self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
        }
    }

    fn clip_payload(&mut self, id: i64) -> Result<crate::store::Payload, String> {
        self.reader()?
            .payload(id)
            .map_err(|e| format!("cannot read the clip: {e}"))?
            .ok_or_else(|| "the clip is no longer stored".to_string())
    }

    /// Makes clip `id`, in `format`, the clipboard's content, unless it
    /// already is. A formatted clip is plain text.
    fn put_on_clipboard(&mut self, hwnd: HWND, id: i64, format: Option<Format>) -> Result<(), String> {
        if clipboard::sequence_number() == self.synced_seq
            && self.synced_clip == Some(id)
            && self.synced_format == format
        {
            return Ok(());
        }
        let payload = self.clip_payload(id)?;
        match format {
            None => clipboard::write_payload(Some(hwnd), &payload)?,
            Some(f) => {
                let text = f.apply(payload.text.as_deref().unwrap_or(""), "", "");
                clipboard::write(Some(hwnd), &[(capture::CF_UNICODETEXT, &clipboard::text_bytes(&text))])?;
            }
        }
        self.synced_seq = clipboard::own_seq();
        self.synced_clip = Some(id);
        self.synced_format = format;
        Ok(())
    }

    /// Puts plain text that isn't a clip on the clipboard, without recording it.
    fn put_text(&mut self, hwnd: HWND, text: &str) -> Result<(), String> {
        clipboard::write(Some(hwnd), &[(capture::CF_UNICODETEXT, &clipboard::text_bytes(text))])?;
        self.synced_seq = clipboard::own_seq();
        self.synced_clip = None;
        self.synced_format = None;
        Ok(())
    }

    /// The Common Formats window closed: paste what it chose into `target`.
    fn chosen(&mut self, hwnd: HWND, id: i64, pop: bool, choice: FormatChoice, target: HWND) {
        dlog!(
            "common formats: {}",
            match &choice {
                FormatChoice::Cancel => "cancelled",
                FormatChoice::Original => "pasting the clip as it is",
                FormatChoice::Text(_) => "pasting the formatted text",
            }
        );
        let written = match choice {
            FormatChoice::Cancel => {
                self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS);
                return;
            }
            FormatChoice::Original => {
                foreground::give_back(target);
                self.put_on_clipboard(hwnd, id, None)
            }
            FormatChoice::Text(t) => {
                foreground::give_back(target);
                self.put_text(hwnd, &t)
            }
        };
        match written {
            Ok(()) => {
                self.send_paste(hwnd, false);
                if pop {
                    self.delete_id(id);
                }
            }
            Err(e) => {
                dlog!("paste: {e}");
                self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
            }
        }
    }

    /// S: clip `index` onto the clipboard, as it was copied.
    fn clip_to_clipboard(&mut self, hwnd: HWND, index: usize) {
        let Some(id) = self.clips.get(index).map(|c| c.id) else { return };
        match self.put_on_clipboard(hwnd, id, None) {
            Ok(()) => {
                let text = strings::on_clipboard_toast(&self.channel_name, index + 1);
                self.show_toast(hwnd, &text, TOAST_MS * 2);
            }
            Err(e) => {
                dlog!("to the clipboard: {e}");
                self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
            }
        }
    }

    /// E: clip `index` to a new file in the Documents folder.
    fn export(&mut self, hwnd: HWND, index: usize) {
        let Some((id, kind)) = self.clips.get(index).map(|c| (c.id, c.kind)) else { return };
        let saved = self.clip_payload(id).and_then(|p| {
            let (ext, bytes) = capture::export_bytes(kind, &p).ok_or(strings::EXPORT_NOTHING)?;
            write_export(&documents_folder()?, ext, &bytes)
        });
        match saved {
            Ok(path) => {
                dlog!("clip {id} exported");
                let text = strings::exported_toast(&self.channel_name, index + 1, &path.display().to_string());
                self.show_toast(hwnd, &text, ERROR_TOAST_MS);
            }
            Err(e) => {
                dlog!("export: {e}");
                self.show_toast(hwnd, &strings::export_failed_toast(&e), ERROR_TOAST_MS);
            }
        }
    }

    /// T: the Tags dialog for clip `index`, once the app state is released.
    fn tag_request(&mut self, hwnd: HWND, index: usize) -> Option<Deferred> {
        if self.modal {
            self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS);
            return None;
        }
        let c = self.clips.get(index)?;
        Some(Deferred::Tag {
            id: c.id,
            header: strings::pm_header(&self.channel_name, index + 1, self.clips.len()),
            tags: c.tags.clone(),
            target: unsafe { GetForegroundWindow() },
        })
    }

    fn set_tags(&mut self, hwnd: HWND, id: i64, tags: String) {
        let Some(c) = self.clips.iter_mut().find(|c| c.id == id) else { return };
        if c.tags == tags {
            return;
        }
        c.tags = tags.clone();
        let toast = if tags.is_empty() { strings::TOAST_TAGS_REMOVED } else { strings::TOAST_TAGS_SAVED };
        self.worker.set_tags(id, tags);
        self.show_toast(hwnd, toast, TOAST_MS * 2);
    }

    fn delete_id(&mut self, id: i64) {
        if let Some(i) = self.clips.iter().position(|c| c.id == id) {
            self.delete_at(i);
        }
    }

    fn delete_at(&mut self, index: usize) {
        if index >= self.clips.len() {
            return;
        }
        let meta = self.clips.remove(index);
        self.worker.delete(meta.id);
        // Its id can be given to the next clip.
        if matches!(self.thumb, Some((id, _)) if id == meta.id) {
            self.thumb = None;
        }
        if self.synced_clip == Some(meta.id) {
            // The clipboard keeps the text, but it's no longer a clip.
            self.synced_clip = None;
        }
        self.update_tip();
    }

    /// Clips the worker deleted to stay within `max_clips`.
    fn removed(&mut self, ids: &[i64]) {
        self.clips.retain(|c| !ids.contains(&c.id));
        if matches!(self.thumb, Some((id, _)) if ids.contains(&id)) {
            self.thumb = None;
        }
        if self.synced_clip.is_some_and(|id| ids.contains(&id)) {
            self.synced_clip = None;
        }
        self.update_tip();
    }

    /// Makes `new` the settings in effect. `first`: at startup, when every
    /// part is applied even if unchanged.
    fn apply_settings(&mut self, hwnd: HWND, new: Settings, first: bool) {
        let old = std::mem::replace(&mut self.settings, new);
        let s = &self.settings;
        hook::set_trigger(s.trigger.vk);
        self.pm.set_preserve(s.preserve_position);
        self.pm.set_formats(s.default_format, s.cycle_formats.clone(), s.revert_format);
        let config = |s: &Settings| worker::Config {
            max_clips: s.max_clips,
            store_duplicates: s.store_duplicates,
            ignore_apps: s.ignore_apps.clone(),
        };
        if first || config(&old) != config(s) {
            self.worker.configure(config(s));
        }
        if first || old.run_at_login != s.run_at_login {
            let exe = std::env::current_exe().map_err(|e| e.to_string());
            let data = (self.paths.mode == Mode::Override).then_some(self.paths.root.as_path());
            if let Err(e) = exe.and_then(|exe| startup::apply(s.run_at_login, &exe, data)) {
                dlog!("run at startup: {e}");
                self.show_toast(hwnd, &strings::startup_failed_toast(&e), ERROR_TOAST_MS);
            }
        }
        let s = &self.settings;
        dlog!(
            "settings: trigger {}, max_clips {}, duplicates {}, toast {}, beep {}, ignore {}, preserve {}, \
             anchor {}, delay {} ms, format {} (revert {}, Z: {}), run at login {}",
            s.trigger,
            s.max_clips,
            s.store_duplicates,
            s.copy_toast,
            s.copy_beep,
            s.ignore_apps.join(","),
            s.preserve_position,
            s.preview_anchor.name(),
            s.preview_delay_ms,
            s.default_format.map_or(crate::formats::NONE_ID, Format::id),
            s.revert_format,
            s.cycle_formats.iter().map(|f| f.id()).collect::<Vec<_>>().join(","),
            s.run_at_login
        );
    }

    /// Reads the settings file again and applies it if it has no errors.
    /// `quiet`: no toast when all is well (the file wasn't touched).
    fn reload_settings(&mut self, hwnd: HWND, quiet: bool) {
        let path = self.paths.settings_file();
        self.settings_stamp = settings::stamp(&path);
        let text = match settings::read_file(&path) {
            Ok(t) => t.unwrap_or_default(),
            Err(e) => {
                dlog!("settings: {e}");
                let msg = strings::settings_rejected_toast(&e, 0);
                self.show_toast(hwnd, &msg, ERROR_TOAST_MS);
                return;
            }
        };
        // A key that is gone gets its default back.
        let loaded = settings::parse(&text, &Settings::default());
        for p in loaded.warnings.iter().chain(&loaded.errors) {
            dlog!("settings file, {p}");
        }
        if let Some(first) = loaded.errors.first() {
            let msg = strings::settings_rejected_toast(&first.to_string(), loaded.errors.len() - 1);
            self.show_toast(hwnd, &msg, ERROR_TOAST_MS);
            return;
        }
        self.apply_settings(hwnd, loaded.settings, false);
        match loaded.warnings.first() {
            Some(w) => {
                let msg = strings::settings_warning_toast(&w.to_string(), loaded.warnings.len() - 1);
                self.show_toast(hwnd, &format!("{}\n{msg}", strings::TOAST_SETTINGS_RELOADED), ERROR_TOAST_MS);
            }
            None if !quiet => self.show_toast(hwnd, strings::TOAST_SETTINGS_RELOADED, TOAST_MS * 2),
            None => {}
        }
    }

    /// Saves `new` to the file (keeping its comments) and applies it.
    fn save_settings(&mut self, hwnd: HWND, new: Settings) {
        let path = self.paths.settings_file();
        if let Err(e) = settings::write_file(&path, &new) {
            dlog!("settings: cannot save: {e}");
            self.show_toast(hwnd, &strings::settings_save_failed(&e), ERROR_TOAST_MS);
        }
        // Our own write isn't a change to reload.
        self.settings_stamp = settings::stamp(&path);
        self.apply_settings(hwnd, new, false);
    }

    fn set_enabled(&mut self, hwnd: HWND, on: bool) {
        if on == self.enabled {
            return;
        }
        if !on {
            self.abort_pm(hwnd, "disabled");
        }
        self.enabled = on;
        hook::set_enabled(on);
        self.tray.set_disabled(!on);
        self.update_tip();
        dlog!("{}", if on { "enabled" } else { "disabled" });
        self.show_toast(hwnd, if on { strings::TOAST_ENABLED } else { strings::TOAST_DISABLED }, ERROR_TOAST_MS);
    }

    fn check_watchdog(&mut self) {
        let Some(hook) = &self.hook else { return };
        let mut lii = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if !unsafe { GetLastInputInfo(&mut lii) }.as_bool() {
            return;
        }
        // GetCursorPos fails while the secure desktop (UAC prompt, Ctrl+Alt+Del)
        // has the input, where the hook can't see keys anyway.
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return;
        }
        let wd = &mut self.watchdog;
        let fresh_input = lii.dwTime != wd.last_input;
        let mouse_still = pt == wd.cursor;
        wd.last_input = lii.dwTime;
        wd.cursor = pt;
        // Keys typed into an elevated window or on the lock screen never reach the hook.
        if !fresh_input || !mouse_still || self.locked || hook::passthrough() {
            return;
        }
        let lag = lii.dwTime.wrapping_sub(hook::last_event_time()) as i32;
        let now = unsafe { GetTickCount() };
        let recent = wd.last_reinstall.is_some_and(|t| now.wrapping_sub(t) < WATCHDOG_MIN_INTERVAL_MS);
        if lag > WATCHDOG_LAG_MS && !recent {
            dlog!("watchdog: input {lag} ms after the hook's last key, mouse still; reinstalling the hook");
            wd.last_reinstall = Some(now);
            hook.reinstall();
        }
    }
}

fn cursor_pos() -> POINT {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    pt
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app state if it exists and isn't already borrowed further
/// up the stack (re-entry from a modal loop).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| match cell.try_borrow_mut() {
        Ok(mut guard) => guard.as_mut().map(f),
        Err(_) => {
            dlog!("app state re-entered; message skipped");
            None
        }
    })
}

/// Creates the window and tray icon, starts capturing into `store`, and runs
/// the message loop until Exit.
pub fn run(paths: Paths, store: Store) -> Result<i32, String> {
    let channel_name = store.channel_name(DEFAULT_CHANNEL).unwrap_or_else(|_| "Default".into());
    let clips = store.list_channel(DEFAULT_CHANNEL).map_err(|e| format!("cannot read the clips: {e}"))?;
    dlog!("{} clips in {{{channel_name}}}", clips.len());
    let (settings, settings_stamp, settings_note) = load_settings(&paths);
    unsafe {
        // A single-threaded apartment, as UI threads should be: WIC (previews)
        // and the shell (links in About) use COM here.
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if hr.is_err() {
            dlog!("CoInitializeEx: {hr:?}");
        }
        let hinst = HINSTANCE(GetModuleHandleW(PCWSTR::null()).map_err(|e| e.to_string())?.0);

        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        TASKBAR_CREATED.store(taskbar_created, Ordering::Relaxed);

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(format!("cannot register the window class: {}", Error::from_thread()));
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("Clipjump Rust"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("cannot create the main window: {e}"))?;

        // Let these through even if a less-privileged process sends them
        // (Explorer or a second instance at a lower integrity level).
        for m in [taskbar_created, WM_APP_ANOTHER_INSTANCE] {
            if m != 0 {
                let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
            }
        }

        let worker = match Worker::start(store, hwnd, WM_APP_WORKER) {
            Ok(w) => w,
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(format!("cannot start the worker thread: {e}"));
            }
        };
        // Learn whether the clipboard already holds the newest clip.
        worker.probe();
        let toast = Popup::new(hinst).inspect_err(|e| dlog!("popup window: {e}")).ok();
        let preview = Popup::new(hinst).inspect_err(|e| dlog!("preview window: {e}")).ok();

        let mut tray = Tray::new(hwnd, hinst);
        tray.set_tip(strings::tray_tip(&channel_name, clips.len()));
        if !tray.add() {
            SetTimer(Some(hwnd), TIMER_TRAY_RETRY, TRAY_RETRY_MS, None);
        }
        SetTimer(Some(hwnd), TIMER_SETTINGS_POLL, SETTINGS_POLL_MS, None);

        let listening = match AddClipboardFormatListener(hwnd) {
            Ok(()) => true,
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(format!("cannot watch the clipboard: {e}"));
            }
        };
        let session_notify = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)
            .inspect_err(|e| dlog!("WTSRegisterSessionNotification: {e}"))
            .is_ok();

        let fg_watch = foreground::Watch::start();
        hook::set_trigger(settings.trigger.vk);
        let hook = Hook::start(hwnd, WM_APP_HOOK).inspect_err(|e| dlog!("{e}"));
        let hook_error = hook.as_ref().err().cloned();
        if hook.is_ok() {
            SetTimer(Some(hwnd), TIMER_WATCHDOG, WATCHDOG_MS, None);
        }

        APP.with(|cell| {
            *cell.borrow_mut() = Some(App {
                hinst,
                paths,
                tray,
                tray_retries: 0,
                about_open: false,
                settings: settings.clone(),
                settings_stamp,
                enabled: true,
                channel_name,
                clips,
                toast,
                preview,
                listening,
                session_notify,
                locked: false,
                pm: PasteMode::new(settings.preserve_position),
                pm_anchor: Anchor::Mouse(POINT::default()),
                pm_view: None,
                pm_shown: false,
                synced_seq: 0,
                synced_clip: None,
                synced_format: None,
                chooser: formats_dlg::Memory::default(),
                modal: false,
                reader: None,
                thumb: None,
                watchdog: Watchdog::default(),
                hook: hook.ok(),
                fg_watch: Some(fg_watch),
                worker,
            })
        });
        with_app(|a| {
            // The worker gets its settings before anything is captured.
            a.apply_settings(hwnd, settings, true);
            if let Some(note) = &settings_note {
                a.show_toast(hwnd, note, ERROR_TOAST_MS);
            }
            if let Some(e) = &hook_error {
                a.show_toast(hwnd, &format!("{e}\nPaste mode is off."), ERROR_TOAST_MS);
            }
        });
        dlog!("window created; watching the clipboard; entering message loop");

        let mut msg = MSG::default();
        loop {
            let r = GetMessageW(&mut msg, None, 0, 0).0;
            if r == 0 {
                break;
            }
            if r == -1 {
                let e = Error::from_thread();
                APP.with(|cell| cell.borrow_mut().take());
                return Err(format!("message loop failed: {e}"));
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Dropping the app removes the tray icon and stops the threads.
        APP.with(|cell| cell.borrow_mut().take());
        Ok(msg.wParam.0 as i32)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            // Restarting the timer collapses a burst of changes into one read.
            if with_app(|a| a.enabled).unwrap_or(true) {
                unsafe { SetTimer(Some(hwnd), TIMER_CAPTURE, CAPTURE_DELAY_MS, None) };
            }
            LRESULT(0)
        }
        WM_APP_HOOK => {
            if let Some(d) = with_app(|a| a.on_hook(hwnd, wparam.0, lparam.0)).flatten() {
                run_deferred(hwnd, d);
            }
            LRESULT(0)
        }
        WM_APP_WORKER => {
            on_worker(hwnd);
            LRESULT(0)
        }
        WM_APP_TRAY => {
            on_tray(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_APP_ANOTHER_INSTANCE => {
            dlog!("another instance was started");
            with_app(|a| a.tray.ensure());
            LRESULT(0)
        }
        WM_TIMER => {
            on_timer(hwnd, wparam.0);
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            match wparam.0 as u32 {
                WTS_SESSION_LOCK => {
                    with_app(|a| {
                        a.locked = true;
                        a.abort_pm(hwnd, "session locked");
                    });
                }
                WTS_SESSION_UNLOCK => {
                    with_app(|a| a.locked = false);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            with_app(|a| {
                a.hook = None;
                a.fg_watch = None;
                if a.listening {
                    unsafe {
                        let _ = RemoveClipboardFormatListener(hwnd);
                    }
                    a.listening = false;
                }
                if a.session_notify {
                    unsafe {
                        let _ = WTSUnRegisterSessionNotification(hwnd);
                    }
                    a.session_notify = false;
                }
                for p in [&a.toast, &a.preview].into_iter().flatten() {
                    p.hide();
                }
                a.tray.remove();
            });
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            dlog!("TaskbarCreated: re-adding the tray icon");
            if with_app(|a| a.tray.readd()).unwrap_or(false) {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_TRAY_RETRY);
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn on_timer(hwnd: HWND, id: usize) {
    match id {
        TIMER_CAPTURE => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_CAPTURE);
            }
            with_app(|a| a.worker.capture());
        }
        TIMER_TOAST => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_TOAST);
            }
            with_app(|a| {
                if let Some(t) = &a.toast {
                    t.hide();
                }
            });
        }
        TIMER_PM_POLL => {
            // Posted messages go before WM_TIMER, so a release the hook saw
            // has already been handled by now.
            if unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } >= 0 {
                with_app(|a| a.abort_pm(hwnd, "Ctrl is up but its release was missed"));
            }
        }
        TIMER_WATCHDOG => {
            with_app(|a| a.check_watchdog());
        }
        TIMER_SETTINGS_POLL => {
            with_app(|a| {
                if settings::stamp(&a.paths.settings_file()) != a.settings_stamp {
                    dlog!("the settings file changed; reloading it");
                    a.reload_settings(hwnd, false);
                }
            });
        }
        TIMER_PREVIEW_DELAY => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_DELAY);
            }
            with_app(|a| {
                if a.pm.is_active() {
                    a.pm_shown = true;
                    if let Some(v) = a.pm_view {
                        a.show_preview(v);
                    }
                }
            });
        }
        TIMER_TRAY_RETRY => {
            let done = with_app(|a| {
                a.tray_retries += 1;
                a.tray.add() || a.tray_retries >= TRAY_RETRY_MAX
            })
            .unwrap_or(false);
            if done {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_TRAY_RETRY);
                }
            }
        }
        _ => {}
    }
}

/// Drains the worker's events, except while paste mode is open: a new clip
/// would shift the clips under the cursor. `end_pm` asks again afterwards.
fn on_worker(hwnd: HWND) {
    with_app(|a| {
        if a.pm.is_active() {
            return;
        }
        while let Some(event) = a.worker.try_event() {
            match event {
                Event::Added { meta, seq, order } => {
                    if matches!(a.thumb, Some((id, _)) if id == meta.id) {
                        a.thumb = None;
                    }
                    a.sync(seq, Some(meta.id));
                    a.clips.insert(0, meta);
                    // Fixed clips kept their places.
                    if let Some(order) = order {
                        model::sort_by_ids(&mut a.clips, &order);
                    }
                    a.pm.clip_added();
                    a.update_tip();
                    if a.settings.copy_toast {
                        let text = strings::copied_toast(&a.channel_name);
                        a.show_toast(hwnd, &text, TOAST_MS);
                    }
                    if a.settings.copy_beep {
                        copy_beep();
                    }
                }
                Event::Synced { seq, clip } => a.sync(seq, clip),
                Event::Reordered(order) => model::sort_by_ids(&mut a.clips, &order),
                Event::Removed(ids) => a.removed(&ids),
                Event::Failed(e) => a.show_toast(hwnd, &strings::save_failed_toast(&e), ERROR_TOAST_MS),
            }
        }
    });
}

/// Opens a dialog that paste mode asked for, with the app state released.
fn run_deferred(hwnd: HWND, d: Deferred) {
    let Some(hinst) = with_app(|a| {
        a.modal = true;
        a.hinst
    }) else {
        return;
    };
    match d {
        Deferred::Tag { id, header, tags, target } => {
            let new = tags_dlg::show(hinst, &header, &tags);
            foreground::give_back(target);
            with_app(|a| {
                a.modal = false;
                if let Some(t) = new {
                    a.set_tags(hwnd, id, t);
                }
            });
        }
        Deferred::Choose { id, text, pop, target } => {
            let mut memory = with_app(|a| a.chooser.clone()).unwrap_or_default();
            let choice = formats_dlg::show(hinst, &text, &mut memory);
            with_app(|a| {
                a.modal = false;
                a.chooser = memory;
                a.chosen(hwnd, id, pop, choice, target);
            });
        }
    }
}

/// The user's Documents folder.
fn documents_folder() -> Result<std::path::PathBuf, String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("cannot find the Documents folder: {e}"))?;
        let path = p.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(std::path::PathBuf::from(path?))
    }
}

/// Writes `bytes` to the first free "Clipjump Rust export N.ext" in `dir`.
fn write_export(dir: &std::path::Path, ext: &str, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    use std::io::Write;
    for n in 1..10_000 {
        let path = dir.join(format!("{}.{ext}", strings::export_name(n)));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                return f.write_all(bytes).map(|()| path).map_err(|e| e.to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Err("too many exported clips in the Documents folder".into())
}

/// Tray callback, `NOTIFYICON_VERSION_4` layout: the event is in LOWORD(lParam),
/// the anchor point in wParam.
fn on_tray(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let event = (lparam.0 as u32) & 0xFFFF;
    let pt = POINT { x: (wparam.0 & 0xFFFF) as u16 as i16 as i32, y: ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32 };
    match event {
        WM_CONTEXTMENU => {
            let state = with_app(|a| MenuState { enabled: a.enabled, run_at_login: a.settings.run_at_login });
            if let Some(cmd) = state.and_then(|state| Tray::show_menu(hwnd, pt, state)) {
                run_command(hwnd, cmd);
            }
        }
        WM_LBUTTONDBLCLK | NIN_KEYSELECT => run_command(hwnd, Command::About),
        _ => {}
    }
}

fn run_command(hwnd: HWND, cmd: Command) {
    dlog!("command {cmd:?}");
    match cmd {
        Command::About => {
            let ctx = with_app(|a| {
                if a.about_open {
                    None
                } else {
                    a.about_open = true;
                    Some((a.hinst, a.paths.clone()))
                }
            })
            .flatten();
            if let Some((hinst, paths)) = ctx {
                about::show(hinst, &paths);
                with_app(|a| a.about_open = false);
            }
        }
        Command::Settings => {
            if settings_dlg::focus_if_open() {
                return;
            }
            let Some((hinst, current, clips)) = with_app(|a| (a.hinst, a.settings.clone(), a.clips.len())) else {
                return;
            };
            match settings_dlg::show(hinst, &current, clips) {
                Choice::Cancel => {}
                Choice::Save(new) => {
                    with_app(|a| a.save_settings(hwnd, new));
                }
                Choice::EditFile => run_command(hwnd, Command::EditSettingsFile),
            }
        }
        Command::EditSettingsFile => {
            let path = with_app(|a| {
                let path = a.paths.settings_file();
                if !path.exists() {
                    let current = a.settings.clone();
                    a.save_settings(hwnd, current);
                }
                path
            });
            // Notepad, as the original's "Advanced" link did: whatever is
            // registered for .toml may not be a text editor. Outside the app
            // state: the shell can run a message loop.
            if let Some(path) = path
                && let Err(e) = shell_open(w!("notepad.exe"), Some(&format!("\"{}\"", path.display())))
            {
                with_app(|a| a.show_toast(hwnd, &strings::open_failed_toast("the settings file", &e), ERROR_TOAST_MS));
            }
        }
        Command::ReloadSettings => {
            with_app(|a| a.reload_settings(hwnd, false));
        }
        Command::OpenDataFolder => {
            if let Some(dir) = with_app(|a| a.paths.data_dir()) {
                let _ = std::fs::create_dir_all(&dir);
                let wide = to_wide(&dir.to_string_lossy());
                if let Err(e) = shell_open(PCWSTR(wide.as_ptr()), None) {
                    with_app(|a| {
                        a.show_toast(hwnd, &strings::open_failed_toast("the data folder", &e), ERROR_TOAST_MS)
                    });
                }
            }
        }
        Command::RunAtStartup => {
            with_app(|a| {
                let new = Settings { run_at_login: !a.settings.run_at_login, ..a.settings.clone() };
                a.save_settings(hwnd, new);
            });
        }
        Command::ToggleEnabled => {
            with_app(|a| a.set_enabled(hwnd, !a.enabled));
        }
        Command::Exit => unsafe {
            let _ = DestroyWindow(hwnd);
        },
    }
}

/// Plays the copy tone of the original Clipjump (AHK `SoundBeep, 1500, 150`).
/// `Beep` plays through the sound card whatever the sound scheme, unlike
/// `MessageBeep`, which is silent under "No Sounds". It blocks for the
/// tone's length, so it runs on a thread of its own.
fn copy_beep() {
    let _ = std::thread::Builder::new().name("beep".into()).spawn(|| unsafe {
        let _ = Beep(1500, 150);
    });
}

/// Opens `file` (a program, folder or document) with the shell.
fn shell_open(file: PCWSTR, params: Option<&str>) -> Result<(), String> {
    let params = params.map(to_wide);
    let p = params.as_ref().map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
    let r = unsafe { ShellExecuteW(None, w!("open"), file, p, PCWSTR::null(), SW_SHOWNORMAL) };
    // Values above 32 mean success.
    if r.0 as usize > 32 { Ok(()) } else { Err(Error::from_thread().message()) }
}

/// The settings at startup. Writes the commented default file on the first
/// run. With errors in the file, the wrong values keep their defaults; the
/// third value is a note to show about that, or about unknown keys.
fn load_settings(paths: &Paths) -> (Settings, Stamp, Option<String>) {
    let path = paths.settings_file();
    let defaults = Settings::default();
    let text = match settings::read_file(&path) {
        Ok(Some(t)) => t,
        Ok(None) => {
            match settings::write_file(&path, &defaults) {
                Ok(()) => dlog!("settings: wrote the default file {}", path.display()),
                Err(e) => dlog!("settings: cannot write the default file {}: {e}", path.display()),
            }
            return (defaults, settings::stamp(&path), None);
        }
        Err(e) => {
            dlog!("settings: {e}");
            return (defaults, settings::stamp(&path), Some(strings::settings_defaults_toast(&e, 0, true)));
        }
    };
    let loaded = settings::parse(&text, &defaults);
    for p in loaded.errors.iter().chain(&loaded.warnings) {
        dlog!("settings file, {p}");
    }
    let note = match (loaded.errors.first(), loaded.warnings.first()) {
        (Some(e), _) => Some(strings::settings_defaults_toast(&e.to_string(), loaded.errors.len() - 1, !loaded.parsed)),
        (None, Some(w)) => Some(strings::settings_warning_toast(&w.to_string(), loaded.warnings.len() - 1)),
        (None, None) => None,
    };
    (loaded.settings, settings::stamp(&path), note)
}
