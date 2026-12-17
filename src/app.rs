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
//!
//! Channels (PLAN.md §1.4): every channel's clips are kept in memory. The
//! active channel is where copies go and where paste mode opens; Up and Down
//! in paste mode, Action Mode and PitSwap change it. Prompts that wait for a
//! key (Action Mode, Delete all, a protected channel) use the preview popup
//! and the hook's prompt keys; worker events wait while one is open, as they
//! do during paste mode.
//!
//! Search-paste mode (PLAN.md §1.3): F in paste mode opens a search box that
//! takes the focus; paste mode stays open underneath (the hook lets every key
//! through meanwhile) and ends when the search does.
//!
//! History (PLAN.md §1.6): the worker adds an entry for each recorded copy,
//! except in the pit channel and in incognito mode. The History window runs
//! modally with the app state released, and asks for changes through
//! `history_request`.
//!
//! Tools (PLAN.md §1.2, §1.5): an edited clip's file is watched by
//! `edit::Edits` (a timer looks at it) and every save goes through the
//! worker. Hold clip sends Ctrl+C and shows what arrives in a prompt, without
//! recording it. Copy file paths, folder path and file contents ask File
//! Explorer (`explorer`). With `win_shortcuts` the hook turns Win+C and Win+X
//! into copies that are recorded, and lets Ctrl+C and Ctrl+X make copies that
//! aren't. The Channel Organizer runs modally like History and asks for
//! changes through `OrgHost`. Editors and Explorer are called with the app
//! state released, as the shell and COM may run message loops.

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
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, HOT_KEY_MODIFIERS, LASTINPUTINFO, MOD_NOREPEAT, RegisterHotKey,
    UnregisterHotKey, VK_CONTROL,
};
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetForegroundWindow, GetMessageW, KillTimer, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetTimer, TranslateMessage, WM_APP, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_CONTEXTMENU,
    WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
    WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::{Error, PCWSTR, w};

use crate::clipboard::{self, Offered};
use crate::formats::Format;
use crate::formats_dlg::{self, Choice as FormatChoice};
use crate::history_dlg::{self, Request};
use crate::hook::{self, EV_KEY, EV_NATIVE_COPY, EV_PROMPT_KEY, EV_RELEASE, EV_TRIGGER, EV_WIN_COPY, Hook};
use crate::hotkey::Hotkey;
use crate::imaging::{self, Pixels};
use crate::model::{self, ClipMeta, DEFAULT_CHANNEL, Kind, NewClip};
use crate::pastemode::{Action, Effect, Entry, Outcome, PasteMode, Step, View, key_for_vk};
use crate::paths::{Mode, Paths};
use crate::popup::{self, Anchor, Block, Item, Popup};
use crate::search::{self, Candidate};
use crate::search_box::{self, SearchBox};
use crate::settings::{self, Settings, Stamp};
use crate::settings_dlg::{self, Choice};
use crate::store::Store;
use crate::tray::{Command, MenuState, Tray};
use crate::worker::{self, Event, Target, Worker};
use crate::{
    about, capture, caret, channel_dlg, dlog, edit, explorer, foreground, ignore_dlg, launch, organizer_dlg, paste,
    startup, strings, tags_dlg,
};

pub const CLASS_NAME: PCWSTR = w!("clipjump-rs.main");
/// Registered message that `--exit` (the setup) posts: exit as from the tray
/// menu. Registered so that it can be let through UIPI by name.
pub const EXIT_MESSAGE: PCWSTR = w!("clipjump-rs.exit");
pub const WM_APP_TRAY: u32 = WM_APP + 1;
/// Posted by a second instance before it exits.
pub const WM_APP_ANOTHER_INSTANCE: u32 = WM_APP + 2;
/// Posted by the worker when it has events.
const WM_APP_WORKER: u32 = WM_APP + 3;
/// Posted by the keyboard hook; wParam is a `hook::EV_*` code.
const WM_APP_HOOK: u32 = WM_APP + 4;
/// Posted by the search box; wParam is a `search_box::SB_*` code.
const WM_APP_SEARCH: u32 = WM_APP + 5;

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
/// Ctrl+Enter in search-paste mode: shows the search box again once the
/// paste has arrived.
const TIMER_SEARCH_SHOW: usize = 8;
const SEARCH_SHOW_MS: u32 = 250;
/// Deletes history entries past `keep_days` while the app runs for days.
const TIMER_HISTORY_TRIM: usize = 9;
const HISTORY_TRIM_MS: u32 = 60 * 60 * 1000;
/// While edits are watched: looks for saved files.
const TIMER_EDIT: usize = 10;
const EDIT_POLL_MS: u32 = 1000;
/// Hold clip: how long to wait for the copy it asked for.
const TIMER_HOLD: usize = 11;
const HOLD_WAIT_MS: u32 = 1500;
/// With `win_shortcuts`, a clipboard change this soon after Ctrl+C or Ctrl+X
/// isn't recorded.
const NATIVE_COPY_MS: u32 = 1000;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static EXIT_REQUESTED: AtomicU32 = AtomicU32::new(0);

/// `RegisterHotKey` ids of the `[hotkeys]` settings.
const HK_ACTION_MODE: i32 = 1;
const HK_PITSWAP: i32 = 2;
const HK_ONE_TIME_STOP: i32 = 3;
const HK_HISTORY: i32 = 4;
const HK_ORGANIZER: i32 = 5;
const HK_HOLD_CLIP: i32 = 6;
const HK_COPY_FILE_PATH: i32 = 7;
const HK_COPY_FOLDER_PATH: i32 = 8;
const HK_COPY_FILE_DATA: i32 = 9;
const HK_ALL: [i32; 9] = [
    HK_ACTION_MODE,
    HK_PITSWAP,
    HK_ONE_TIME_STOP,
    HK_HISTORY,
    HK_ORGANIZER,
    HK_HOLD_CLIP,
    HK_COPY_FILE_PATH,
    HK_COPY_FOLDER_PATH,
    HK_COPY_FILE_DATA,
];

/// Virtual-key codes the prompts wait for.
const VK_ESCAPE: u32 = 0x1B;
const VK_INSERT: u32 = 0x2D;
const VK_F2: u32 = 0x71;
const VK_Y: u32 = 0x59;
const VK_N: u32 = 0x4E;
const VK_NUMPAD0: u32 = 0x60;

/// A channel: its name and clips, newest first. Its id is its index.
struct Channel {
    name: String,
    clips: Vec<ClipMeta>,
}

/// A prompt in the preview popup that waits for a key.
enum Prompt {
    /// Action Mode; `keys`: F2 shows the paste-mode keys instead.
    Action { keys: bool },
    /// Delete all clips of `channel`?
    DeleteAll { channel: u32 },
    /// Record a copy in protected `channel`?
    Protected { clip: Box<NewClip>, channel: u32, seq: u32 },
    /// Hold clip: what was copied, shown and not recorded.
    Hold { clip: Box<NewClip>, seq: u32 },
}

impl Prompt {
    /// The keys it waits for (without Ctrl, Alt or Win).
    fn keys(&self) -> Vec<u32> {
        match self {
            Prompt::Action { .. } => {
                let mut k: Vec<u32> = (0x30..=0x39).chain(VK_NUMPAD0..=VK_NUMPAD0 + 9).collect();
                k.extend(b"PTDREHOCXFBL".iter().map(|&c| u32::from(c)));
                k.extend([VK_F2, VK_ESCAPE]);
                k
            }
            Prompt::DeleteAll { .. } => vec![VK_Y, VK_N, VK_ESCAPE],
            Prompt::Protected { .. } => vec![VK_Y, VK_N, VK_ESCAPE, VK_INSERT],
            Prompt::Hold { .. } => vec![VK_INSERT, VK_F2, VK_ESCAPE],
        }
    }
}

/// Search-paste mode, while its box is open.
struct Search {
    sbox: SearchBox,
    /// Every clip, in the order matches are offered.
    cands: Vec<Candidate>,
    terms: Vec<String>,
    /// Indices into `cands`, and the one shown.
    matches: Vec<usize>,
    pos: usize,
    /// The window that was in front, to paste into.
    target: HWND,
    /// The clip paste mode showed (channel, index), shown while the box is
    /// empty.
    start: Option<(u32, usize)>,
    /// Where paste mode's preview was, for Ctrl+F.
    pm_anchor: Anchor,
}

impl Search {
    /// The clip shown (channel, index): the match, or with nothing typed yet,
    /// paste mode's clip.
    fn current(&self) -> Option<(u32, usize)> {
        if self.terms.is_empty() {
            return self.start;
        }
        let c = &self.cands[*self.matches.get(self.pos)?];
        Some((c.channel, c.index))
    }
}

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
    /// Every channel, by id; never empty.
    channels: Vec<Channel>,
    /// Where copies go and paste mode opens.
    active: u32,
    /// PitSwap is on: the channel to go back to.
    pit_return: Option<u32>,
    /// Incognito (tray menu): copies are not added to the history. Not saved.
    incognito: bool,
    search: Option<Search>,
    /// One-time stop: the token of the stop in effect, 0 = none; and the last
    /// token given out.
    once: u32,
    once_tokens: u32,
    /// The prompt in the preview popup, if any.
    prompt: Option<Prompt>,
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
    /// Clips and history entries open in an editor.
    edits: edit::Edits,
    /// Hold clip sent Ctrl+C: the next clipboard change is held.
    hold_pending: bool,
    /// `win_shortcuts`: when a Ctrl+C or Ctrl+X went through, so the copy it
    /// makes isn't recorded.
    native_copy: Option<u32>,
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
    /// Released with Common Formats: choose a format for clip `id`'s text
    /// (None: a held copy's).
    Choose { id: Option<i64>, text: String, pop: bool, target: HWND },
    /// Released with Move or Copy: choose the channel for clip `id`.
    Channel { id: i64, header: String, copy: bool, target: HWND },
    /// Action Mode R: a new name for `channel`.
    Rename { channel: u32, target: HWND },
    /// A tray command from Action Mode (Settings).
    Command(Command),
    /// Start the editor of a prepared edit.
    Edit(EditStart),
    /// Action Mode C, X or F, or their hotkeys: ask File Explorer.
    Explorer(FromExplorer),
    /// Action Mode L: the ignore list.
    IgnoreList,
}

/// An edit whose file is written, for the editor to open.
struct EditStart {
    target: edit::Target,
    path: std::path::PathBuf,
    image: bool,
    editor: String,
    /// What the toast calls it.
    what: String,
}

/// What to copy from File Explorer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FromExplorer {
    /// The paths of the selected files, one per line.
    Paths,
    /// The path of the folder shown.
    Folder,
    /// The contents of the one selected file.
    FileData,
}

impl App {
    /// The active channel.
    fn ch(&self) -> &Channel {
        &self.channels[self.active as usize]
    }

    /// The active channel's clips.
    fn clips(&self) -> &[ClipMeta] {
        &self.ch().clips
    }

    fn clips_mut(&mut self) -> &mut Vec<ClipMeta> {
        &mut self.channels[self.active as usize].clips
    }

    fn name(&self, channel: u32) -> &str {
        self.channels.get(channel as usize).map_or("?", |c| c.name.as_str())
    }

    fn count(&self) -> u32 {
        self.channels.len() as u32
    }

    /// The channel and index of clip `id`, wherever it is.
    fn find(&self, id: i64) -> Option<(u32, usize)> {
        self.channels
            .iter()
            .enumerate()
            .find_map(|(ch, c)| c.clips.iter().position(|m| m.id == id).map(|i| (ch as u32, i)))
    }

    fn update_tip(&mut self) {
        let (name, n) = (self.ch().name.clone(), self.clips().len());
        let mut tip = if !self.enabled {
            strings::tray_tip_disabled(&name, n)
        } else if self.once != 0 {
            strings::tray_tip_once(&name, n)
        } else {
            strings::tray_tip(&name, n)
        };
        if self.incognito {
            tip = strings::tray_tip_incognito(&tip);
        }
        self.tray.set_tip(tip);
        self.tray.set_paused(!self.enabled || self.once != 0);
        // The Organizer shows the clips and the active channel.
        organizer_dlg::notify();
    }

    /// Whether a copy recorded in `channel` goes into the history too.
    fn history_on(&self, channel: u32) -> bool {
        !self.incognito && self.settings.keep_days > 0 && !self.name(channel).trim().eq_ignore_ascii_case(model::PIT)
    }

    /// Where a copy goes now.
    fn capture_target(&self) -> Target {
        Target {
            channel: self.active,
            protected: model::is_protected(&self.ch().name),
            once: self.once,
            history: self.history_on(self.active),
            own: false,
            hold: false,
        }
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
                // Paste mode takes the popup: a prompt closes as with Esc.
                if self.prompt.is_some() {
                    self.answer_prompt(hwnd, VK_ESCAPE);
                }
                // Something unrecorded, unless there is nothing to paste at all.
                let live = clipboard::sequence_number() != self.synced_seq && clipboard::offered() != Offered::Nothing;
                let view = self.pm.start(self.active, self.clips().len(), live);
                dlog!(
                    "paste mode: open on {:?} of {} clips in channel {}",
                    view.entry,
                    self.clips().len(),
                    self.active
                );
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
                // Search-paste mode ends paste mode itself.
                if !self.pm.is_active() || self.search.is_some() {
                    return None;
                }
                let outcome = self.pm.release(arg != 0);
                self.end_pm(hwnd);
                dlog!("paste mode: {outcome:?}");
                self.commit(hwnd, outcome)
            }
            EV_PROMPT_KEY => self.answer_prompt(hwnd, arg as u32),
            EV_WIN_COPY => {
                // win_shortcuts: Win+C or Win+X copies as Ctrl+C or Ctrl+X
                // would, and the copy is recorded.
                self.native_copy = None;
                let ctrl_down = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
                if let Err(e) = paste::send_ctrl(arg as u16, ctrl_down) {
                    dlog!("win shortcut: {e}");
                }
                None
            }
            EV_NATIVE_COPY => {
                self.native_copy = Some(unsafe { GetTickCount() });
                None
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
                if let Some(c) = self.clips_mut().get_mut(i) {
                    c.fixed = !c.fixed;
                    let (id, fixed) = (c.id, c.fixed);
                    self.worker.set_fixed(id, fixed);
                }
            }
            Effect::MoveToFirst(i) => {
                if let Some(id) = self.clips().get(i).map(|c| c.id) {
                    self.move_to_front_local(self.active, id);
                    self.worker.move_to_front(self.active, id);
                    if let Some(at) = self.clips().iter().position(|c| c.id == id) {
                        view = self.pm.select(at).or(view);
                    }
                }
            }
            Effect::Channel(delta) => {
                let to = model::step_channel(self.active, delta, self.count());
                self.pit_return = None;
                self.active = to;
                self.update_tip();
                view = self.pm.switch(to, self.clips().len()).or(view);
                dlog!("paste mode: channel {to}");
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
            Effect::Edit(i) => {
                self.closed_by_key(hwnd);
                if let Some(id) = self.clips().get(i).map(|c| c.id) {
                    let what = strings::edit_clip_name(&self.ch().name, i + 1);
                    let content = self.clip_edit_bytes(id);
                    match self.prepare_edit(edit::Target::Clip(id), content, what) {
                        Ok(start) => deferred = Some(Deferred::Edit(start)),
                        Err(e) => self.edit_failed(hwnd, &e),
                    }
                }
            }
            Effect::Search => {
                self.start_search(hwnd);
                view = None;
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
        if self.search.take().is_some() {
            hook::set_idle();
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_PM_POLL);
            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_DELAY);
            let _ = KillTimer(Some(hwnd), TIMER_SEARCH_SHOW);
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

    /// Q, or Move to the clip's own channel: the clip goes to the front of
    /// `channel`; fixed clips keep their places.
    fn move_to_front_local(&mut self, channel: u32, id: i64) {
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        if let Some(i) = c.clips.iter().position(|m| m.id == id) {
            let clips = std::mem::take(&mut c.clips);
            c.clips = model::move_to_front(clips, i, |m| m.fixed);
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
        let n = self.clips().len();
        let channel_name = self.ch().name.clone();
        let format_name = v.format.map(Format::name);
        let mut image = None;
        let mut details = None;
        let mut note = None;
        let (header, body) = match v.entry {
            None => {
                let mut body = strings::PM_EMPTY.to_string();
                if self.count() > 1 {
                    body = format!("{body}\n{}", strings::PM_EMPTY_CHANNELS);
                }
                (strings::pm_header(&channel_name, 0, 0), body)
            }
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
                (strings::pm_header_live(&channel_name), body)
            }
            Some(Entry::Clip(i)) => {
                let (id, kind, preview, fixed, tags) = match self.clips().get(i) {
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
                (strings::pm_header(&channel_name, i + 1, n), body)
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
            action => {
                let all_hint;
                let (title, color, what, next) = match action {
                    Action::Cancel => (
                        strings::PM_CANCEL_TITLE,
                        popup::ACCENT_CANCEL,
                        strings::PM_CANCEL_HINT,
                        v.on_clip.then_some(strings::PM_CANCEL_NEXT),
                    ),
                    Action::Delete => (
                        strings::PM_DELETE_TITLE,
                        popup::ACCENT_DELETE,
                        strings::PM_DELETE_HINT,
                        Some(strings::PM_DELETE_NEXT),
                    ),
                    Action::Move => {
                        (strings::PM_MOVE_TITLE, popup::ACCENT, strings::PM_MOVE_HINT, Some(strings::PM_MOVE_NEXT))
                    }
                    Action::Copy => {
                        (strings::PM_COPY_TITLE, popup::ACCENT, strings::PM_COPY_HINT, Some(strings::PM_COPY_NEXT))
                    }
                    _ => {
                        all_hint = strings::pm_delete_all_hint(&channel_name, n);
                        (
                            strings::PM_DELETE_ALL_TITLE,
                            popup::ACCENT_DELETE,
                            all_hint.as_str(),
                            Some(strings::PM_DELETE_ALL_NEXT),
                        )
                    }
                };
                titled = format!("{title} \u{00B7} {header}");
                hint = match next {
                    Some(next) => format!("{what}\n{next}"),
                    None => what.to_string(),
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

    // Search-paste mode.

    /// F in paste mode: opens the search box where the preview is, and the
    /// preview moves below it. Paste mode stays open.
    fn start_search(&mut self, hwnd: HWND) {
        if self.search.is_some() {
            return;
        }
        let at = match self.preview.as_ref().and_then(|p| p.rect()) {
            Some(r) => POINT { x: r.left, y: r.top },
            None => match self.pm_anchor {
                Anchor::Mouse(p) => POINT { x: p.x + 16, y: p.y + 16 },
                Anchor::Fixed(p) => p,
                Anchor::Caret(r) => POINT { x: r.left, y: r.bottom + 4 },
            },
        };
        let sbox = match SearchBox::open(self.hinst, hwnd, WM_APP_SEARCH, at) {
            Ok(b) => b,
            Err(e) => {
                dlog!("search-paste mode: {e}");
                self.show_toast(hwnd, &e, ERROR_TOAST_MS);
                return;
            }
        };
        let start = self.pm_view.and_then(|v| match v.entry {
            Some(Entry::Clip(i)) => Some((v.channel, i)),
            _ => None,
        });
        let cands = self.candidates();
        dlog!("search-paste mode: open over {} clips", cands.len());
        // Every key goes to the box now; Ctrl going up doesn't paste.
        hook::set_search();
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_PM_POLL);
            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_DELAY);
        }
        self.pm_shown = true;
        let pm_anchor = std::mem::replace(&mut self.pm_anchor, Anchor::Fixed(sbox.below()));
        let target = unsafe { GetForegroundWindow() };
        sbox.show();
        self.search =
            Some(Search { sbox, cands, terms: Vec::new(), matches: Vec::new(), pos: 0, target, start, pm_anchor });
        self.show_search();
    }

    /// Every clip, active channel first, newest first in each channel, with
    /// its text and tags to search.
    fn candidates(&mut self) -> Vec<Candidate> {
        let texts: std::collections::HashMap<i64, String> = self
            .reader()
            .and_then(|r| r.search_texts().map_err(|e| e.to_string()))
            .inspect_err(|e| dlog!("search-paste mode: {e}"))
            .map(|v| v.into_iter().collect())
            .unwrap_or_default();
        let mut out = Vec::new();
        for ch in search::channel_order(self.active, self.count()) {
            for (index, c) in self.channels[ch as usize].clips.iter().enumerate() {
                let hay = match texts.get(&c.id) {
                    Some(t) => search::haystack(t),
                    None => search::haystack(&format!("{}\n{}", c.preview, c.tags)),
                };
                out.push(Candidate { channel: ch, index, id: c.id, hay });
            }
        }
        out
    }

    /// The preview under the search box: the match, or why there is none.
    fn show_search(&mut self) {
        let Some(s) = &self.search else { return };
        let searching = !s.terms.is_empty();
        let counter = searching.then(|| strings::search_match(s.pos + 1, s.matches.len()));
        let clip = s.current().and_then(|(ch, i)| {
            let c = self.channels.get(ch as usize)?;
            let m = c.clips.get(i)?;
            Some((ch, i, c.clips.len(), m.id, m.kind, m.preview.clone(), m.fixed, m.tags.clone()))
        });
        let anchor = self.pm_anchor;
        let format_name = self.pm.format().map(Format::name);
        let (title, color, details, body, image) = match clip.clone() {
            None if searching => (
                strings::SEARCH_NO_MATCH.to_string(),
                popup::ACCENT_CANCEL,
                None,
                strings::SEARCH_NO_MATCH_HINT.to_string(),
                None,
            ),
            None => (strings::SEARCH_CUE.to_string(), popup::ACCENT, None, strings::SEARCH_START.to_string(), None),
            Some((ch, i, n, id, kind, preview, fixed, tags)) => {
                let format = format_name.filter(|_| kind == Kind::Text);
                let details = match (counter, strings::pm_details(fixed, &tags, format)) {
                    (Some(c), Some(d)) => Some(format!("{c} \u{00B7} {d}")),
                    (c, d) => c.or(d),
                };
                let (body, image) = if kind == Kind::Image {
                    (preview, Some(id))
                } else {
                    let more = preview.chars().count() >= capture::PREVIEW_CHARS;
                    (strings::preview_body(&preview, more), None)
                };
                (strings::pm_header(self.name(ch), i + 1, n), popup::ACCENT, details, body, image)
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
        let mut items = vec![Item::Text(Block { text: &title, color, bold: true })];
        if let Some(d) = &details {
            items.push(dim(d));
        }
        items.extend(picture);
        let body_color = if image.is_some() { popup::DIM } else { popup::FG };
        items.push(Item::Text(Block { text: &body, color: body_color, bold: false }));
        if clip.is_some() && !searching {
            items.push(dim(strings::SEARCH_START));
        }
        items.push(dim(strings::SEARCH_KEYS));
        if let Some(p) = self.preview.as_mut() {
            p.show(&items, anchor);
        }
    }

    /// A message from the search box.
    fn on_search(&mut self, hwnd: HWND, code: usize) -> Option<Deferred> {
        let s = self.search.as_mut()?;
        match code {
            search_box::SB_CHANGED => {
                s.terms = search::terms(&s.sbox.text());
                s.matches = search::find(&s.cands, &s.terms);
                s.pos = 0;
                self.show_search();
            }
            search_box::SB_NEXT | search_box::SB_PREV if !s.matches.is_empty() => {
                let n = s.matches.len();
                s.pos = if code == search_box::SB_NEXT { (s.pos + 1) % n } else { (s.pos + n - 1) % n };
                self.show_search();
            }
            search_box::SB_ENTER => return self.search_paste(hwnd, false),
            search_box::SB_MULTI => return self.search_paste(hwnd, true),
            search_box::SB_BACK => self.search_back(hwnd),
            search_box::SB_ESCAPE => self.cancel_search(hwnd, true),
            search_box::SB_DEACTIVATED => self.cancel_search(hwnd, false),
            _ => {}
        }
        None
    }

    /// Enter: pastes the clip shown into the window that was in front and
    /// ends search-paste mode; `multi` (Ctrl+Enter): stays in it.
    fn search_paste(&mut self, hwnd: HWND, multi: bool) -> Option<Deferred> {
        let s = self.search.as_ref()?;
        let (ch, i) = s.current()?;
        let target = s.target;
        let c = self.channels.get(ch as usize)?.clips.get(i)?;
        let (id, kind) = (c.id, c.kind);
        // Formats change text only.
        let format = self.pm.format().filter(|_| kind == Kind::Text);
        dlog!("search-paste mode: paste clip {} of channel {ch}{}", i + 1, if multi { ", stay" } else { "" });
        if multi {
            s.sbox.hide();
            foreground::give_back(target);
            let ctrl_down = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
            self.paste_clip(hwnd, id, format.filter(|&f| f != Format::Common), ctrl_down);
            unsafe { SetTimer(Some(hwnd), TIMER_SEARCH_SHOW, SEARCH_SHOW_MS, None) };
            return None;
        }
        // The focus goes back while the box is still ours to give it from.
        s.sbox.hide();
        foreground::give_back(target);
        self.pm.abort();
        self.end_pm(hwnd);
        if format == Some(Format::Common) && !self.modal {
            match self.clip_payload(id) {
                Ok(p) => {
                    return Some(Deferred::Choose {
                        id: Some(id),
                        text: p.text.unwrap_or_default(),
                        pop: false,
                        target,
                    });
                }
                Err(e) => {
                    dlog!("paste: {e}");
                    self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
                    return None;
                }
            }
        }
        self.paste_clip(hwnd, id, format.filter(|&f| f != Format::Common), false);
        None
    }

    /// Ctrl+F: back to paste mode, on the match shown.
    fn search_back(&mut self, hwnd: HWND) {
        let Some(s) = self.search.take() else { return };
        let current = if s.terms.is_empty() { None } else { s.current() };
        let (target, anchor) = (s.target, s.pm_anchor);
        s.sbox.hide();
        foreground::give_back(target);
        drop(s);
        dlog!("search-paste mode: back to paste mode");
        self.pm_anchor = anchor;
        hook::set_active();
        let mut view = self.pm_view;
        if let Some((ch, i)) = current {
            if ch != self.active {
                self.pit_return = None;
                self.active = ch;
                self.update_tip();
                view = self.pm.switch(ch, self.clips().len()).or(view);
            }
            view = self.pm.select(i).or(view);
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_SEARCH_SHOW);
            SetTimer(Some(hwnd), TIMER_PM_POLL, PM_POLL_MS, None);
        }
        if let Some(v) = view {
            self.present(v);
        }
    }

    /// Esc, or the box lost the focus: ends paste mode without pasting.
    /// `give_back`: the focus goes back to the window that had it.
    fn cancel_search(&mut self, hwnd: HWND, give_back: bool) {
        let Some(s) = &self.search else { return };
        dlog!("search-paste mode: cancelled{}", if give_back { "" } else { " (another window took the focus)" });
        if give_back {
            s.sbox.hide();
            foreground::give_back(s.target);
        }
        self.pm.abort();
        self.end_pm(hwnd);
        self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS);
    }

    /// Puts clip `id` on the clipboard in `format` and pastes it.
    fn paste_clip(&mut self, hwnd: HWND, id: i64, format: Option<Format>, ctrl_down: bool) {
        match self.put_on_clipboard(hwnd, id, format) {
            Ok(()) => self.send_paste(hwnd, ctrl_down),
            Err(e) => {
                dlog!("paste: {e}");
                self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
            }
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
            Outcome::Move { index } | Outcome::Copy { index } => {
                if self.modal {
                    self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS);
                    return None;
                }
                let id = self.clips().get(index)?.id;
                return Some(Deferred::Channel {
                    id,
                    header: strings::pm_header(&self.ch().name, index + 1, self.clips().len()),
                    copy: matches!(outcome, Outcome::Copy { .. }),
                    target: unsafe { GetForegroundWindow() },
                });
            }
            Outcome::DeleteAll => {
                if !self.clips().is_empty() {
                    self.open_prompt(Prompt::DeleteAll { channel: self.active }, false);
                }
            }
            // Common Formats on a text clip: choose the format now, unless
            // one of our dialogs is already open (then paste it as it is).
            Outcome::Paste { index, pop, format: Some(Format::Common) }
                if !self.modal && self.clips().get(index).is_some_and(|c| c.kind == Kind::Text) =>
            {
                let id = self.clips()[index].id;
                match self.clip_payload(id) {
                    Ok(p) => {
                        let target = unsafe { GetForegroundWindow() };
                        return Some(Deferred::Choose { id: Some(id), text: p.text.unwrap_or_default(), pop, target });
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
                let Some(c) = self.clips().get(index) else { return };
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
    /// `id`: the clip, or None for a held copy (on the clipboard already).
    fn chosen(&mut self, hwnd: HWND, id: Option<i64>, pop: bool, choice: FormatChoice, target: HWND) {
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
                match id {
                    Some(id) => self.put_on_clipboard(hwnd, id, None),
                    None => Ok(()),
                }
            }
            FormatChoice::Text(t) => {
                foreground::give_back(target);
                self.put_text(hwnd, &t)
            }
        };
        match written {
            Ok(()) => {
                self.send_paste(hwnd, false);
                if pop && let Some(id) = id {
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
        let Some(id) = self.clips().get(index).map(|c| c.id) else { return };
        match self.put_on_clipboard(hwnd, id, None) {
            Ok(()) => {
                let text = strings::on_clipboard_toast(&self.ch().name, index + 1);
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
        let Some((id, kind)) = self.clips().get(index).map(|c| (c.id, c.kind)) else { return };
        let saved = self.clip_payload(id).and_then(|p| {
            let (ext, bytes) = capture::export_bytes(kind, &p).ok_or(strings::EXPORT_NOTHING)?;
            export_file(ext, &bytes)
        });
        match saved {
            Ok(path) => {
                dlog!("clip {id} exported");
                let text = strings::exported_toast(&self.ch().name, index + 1, &path.display().to_string());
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
        let c = self.clips().get(index)?;
        Some(Deferred::Tag {
            id: c.id,
            header: strings::pm_header(&self.ch().name, index + 1, self.clips().len()),
            tags: c.tags.clone(),
            target: unsafe { GetForegroundWindow() },
        })
    }

    fn set_tags(&mut self, hwnd: HWND, id: i64, tags: String) {
        let Some((ch, i)) = self.find(id) else { return };
        let c = &mut self.channels[ch as usize].clips[i];
        if c.tags == tags {
            return;
        }
        c.tags = tags.clone();
        let toast = if tags.is_empty() { strings::TOAST_TAGS_REMOVED } else { strings::TOAST_TAGS_SAVED };
        self.worker.set_tags(id, tags);
        self.show_toast(hwnd, toast, TOAST_MS * 2);
    }

    // Editing clips.

    /// What clip `id` puts in its editor's file: whether it is a picture,
    /// and the bytes (UTF-8 text, or a PNG).
    fn clip_edit_bytes(&mut self, id: i64) -> Result<(bool, Vec<u8>), String> {
        let (ch, i) = self.find(id).ok_or(strings::EDIT_GONE)?;
        let kind = self.channels[ch as usize].clips[i].kind;
        if kind == Kind::Files {
            return Err(strings::EDIT_FILES.into());
        }
        let p = self.clip_payload(id)?;
        if kind == Kind::Image {
            let png = p.formats.into_iter().find(|(n, _)| n == capture::FMT_PNG).ok_or(strings::EDIT_NOTHING)?.1;
            return Ok((true, png));
        }
        let text = p.text.ok_or(strings::EDIT_NOTHING)?;
        Ok((false, text_file_bytes(&text)))
    }

    /// Writes `content` to the target's file. The editor starts once the app
    /// state is released (`launch_edit`).
    fn prepare_edit(
        &mut self,
        target: edit::Target,
        content: Result<(bool, Vec<u8>), String>,
        what: String,
    ) -> Result<EditStart, String> {
        let (image, bytes) = content?;
        let path = self.edits.prepare(target, image, &bytes)?;
        let s = &self.settings;
        let editor = if image { s.image_editor.clone() } else { s.text_editor.clone() };
        Ok(EditStart { target, path, image, editor, what })
    }

    fn edit_failed(&mut self, hwnd: HWND, e: &str) {
        dlog!("edit: {e}");
        self.show_toast(hwnd, &strings::edit_failed_toast(e), ERROR_TOAST_MS);
    }

    /// The edit timer: saved files go to the worker.
    fn poll_edits(&mut self, hwnd: HWND) {
        for s in self.edits.poll() {
            match s.target {
                edit::Target::Clip(id) => self.worker.edit_clip(id, s.path, s.image),
                edit::Target::History(id) => self.worker.edit_history(id, s.path),
            }
        }
        if self.edits.is_empty() {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_EDIT);
            }
        }
    }

    /// An edited clip was saved: it keeps its place.
    fn edited(&mut self, hwnd: HWND, meta: ClipMeta) {
        let id = meta.id;
        if let Some((ch, i)) = self.find(id) {
            self.channels[ch as usize].clips[i] = meta;
        }
        if matches!(self.thumb, Some((t, _)) if t == id) {
            self.thumb = None;
        }
        if self.synced_clip == Some(id) {
            // The clipboard holds the old version: paste mode writes the new one.
            self.synced_clip = None;
        }
        self.show_toast(hwnd, strings::TOAST_EDITED, TOAST_MS * 2);
    }

    // Hold clip and copies from File Explorer.

    /// Hold clip (Action Mode B, its hotkey): copies the selection in the
    /// window in front; the copy is shown, not recorded.
    fn hold(&mut self, hwnd: HWND) {
        if self.pm.is_active() || self.prompt.is_some() {
            return;
        }
        dlog!("hold: sending Ctrl+C");
        self.hold_pending = true;
        unsafe { SetTimer(Some(hwnd), TIMER_HOLD, HOLD_WAIT_MS, None) };
        let ctrl_down = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
        if let Err(e) = paste::send_ctrl(0x43, ctrl_down) {
            self.hold_pending = false;
            dlog!("hold: {e}");
            self.show_toast(hwnd, &strings::copy_failed(&e), ERROR_TOAST_MS);
        }
    }

    /// The clipboard changed (after the debounce): record it, hold it, or
    /// leave it (a Ctrl+C with `win_shortcuts`).
    fn clipboard_changed(&mut self, hwnd: HWND) {
        if std::mem::take(&mut self.hold_pending) {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_HOLD);
            }
            self.native_copy = None;
            self.worker.capture(Target { hold: true, ..self.capture_target() });
            return;
        }
        if let Some(t) = self.native_copy.take()
            && unsafe { GetTickCount() }.wrapping_sub(t) < NATIVE_COPY_MS
        {
            dlog!("clipboard changed after Ctrl+C or Ctrl+X: not recorded (win_shortcuts)");
            return;
        }
        if self.enabled {
            self.worker.capture(self.capture_target());
        }
    }

    /// Puts text on the clipboard and records it as a copy.
    fn copy_text(&mut self, hwnd: HWND, text: &str) -> Result<(), String> {
        self.put_text(hwnd, text)?;
        self.worker.capture(Target { own: true, ..self.capture_target() });
        Ok(())
    }

    /// Copy file contents: an image file as a picture, else its text.
    fn copy_file(&mut self, hwnd: HWND, path: &str) -> Result<(), String> {
        if capture::is_image_file(path) {
            let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            let png = imaging::decode(&bytes).and_then(|px| imaging::encode_png(&px))?;
            let p = crate::store::Payload { text: None, formats: vec![(capture::FMT_PNG.to_string(), png)] };
            clipboard::write_payload(Some(hwnd), &p)?;
        } else {
            let text = edit::read_text_file(std::path::Path::new(path))?;
            clipboard::write(Some(hwnd), &[(capture::CF_UNICODETEXT, &clipboard::text_bytes(&text))])?;
        }
        self.synced_seq = clipboard::own_seq();
        self.synced_clip = None;
        self.synced_format = None;
        self.worker.capture(Target { own: true, ..self.capture_target() });
        Ok(())
    }

    /// What File Explorer answered (`explorer_query`), onto the clipboard.
    fn copy_from_explorer(&mut self, hwnd: HWND, what: FromExplorer, got: Result<Vec<String>, String>) {
        let done = got.and_then(|paths| match (what, paths.as_slice()) {
            (_, []) => Err(strings::NOTHING_SELECTED.to_string()),
            (FromExplorer::FileData, [one]) => self.copy_file(hwnd, one),
            (FromExplorer::FileData, _) => Err(strings::ONE_FILE.to_string()),
            _ => self.copy_text(hwnd, &paths.join("\r\n")),
        });
        if let Err(e) = done {
            dlog!("copy from explorer ({what:?}): {e}");
            let text = if what == FromExplorer::FileData {
                strings::copy_file_failed(&e)
            } else {
                strings::copy_path_failed(&e)
            };
            self.show_toast(hwnd, &text, ERROR_TOAST_MS);
        }
    }

    // The Channel Organizer.

    /// A change the Organizer asks for (not Edit, Paste: see `OrgHost`).
    fn organizer_request(&mut self, hwnd: HWND, r: organizer_dlg::Request) -> Result<(), String> {
        use organizer_dlg::Request as R;
        let n = self.count();
        match r {
            R::NewChannel(name) => {
                let id = self.new_channel();
                self.set_channel_name(id, &name);
            }
            R::RenameChannel(ch, name) if ch < n => self.set_channel_name(ch, &name),
            R::DeleteChannel(ch) if ch > 0 && ch < n => {
                let gone = self.channels.remove(ch as usize);
                let ids: Vec<i64> = gone.clips.iter().map(|m| m.id).collect();
                self.worker.delete_channel(ch);
                self.forget(&ids);
                let shift = |c: u32| if c > ch { c - 1 } else { c };
                self.active = if self.active == ch { DEFAULT_CHANNEL } else { shift(self.active) };
                self.pit_return = self.pit_return.filter(|&c| c != ch).map(shift);
                self.pm.forget_channels();
                dlog!("organizer: channel {ch} deleted with {} clips", ids.len());
            }
            R::SwapChannels(a, b) if a > 0 && b > 0 && a < n && b < n && a.abs_diff(b) == 1 => {
                self.channels.swap(a as usize, b as usize);
                self.worker.swap_channels(a, b);
                self.active = swapped(self.active, a, b);
                self.pit_return = self.pit_return.map(|c| swapped(c, a, b));
                self.pm.forget_channels();
            }
            R::SetActive(ch) if ch < n => {
                self.pit_return = None;
                self.active = ch;
                dlog!("organizer: channel {ch} is active");
            }
            R::SetOrder(ch, ids) if ch < n => {
                model::sort_by_ids(&mut self.channels[ch as usize].clips, &ids);
                self.worker.set_order(ch, ids);
            }
            R::MoveClip { id, to, copy } => self.move_or_copy(hwnd, id, to, copy),
            R::Delete(id) => self.delete_id(id),
            R::ToClipboard(id) => self.put_on_clipboard(hwnd, id, None)?,
            r => return Err(format!("not possible now: {r:?}")),
        }
        self.update_tip();
        Ok(())
    }

    /// Names `channel` (its number if `name` is empty), without a toast.
    fn set_channel_name(&mut self, channel: u32, name: &str) {
        let name = model::channel_name(channel, name);
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        if c.name != name {
            c.name = name.clone();
            self.worker.rename_channel(channel, name);
        }
    }

    /// Deletes clip `id` (a pop after Common Formats), wherever it is now.
    fn delete_id(&mut self, id: i64) {
        if let Some((ch, i)) = self.find(id) {
            if ch != self.active {
                self.pm.clip_removed(ch, i);
            }
            self.delete_in(ch, i);
        }
    }

    /// Deletes clip `index` of the active channel.
    fn delete_at(&mut self, index: usize) {
        self.delete_in(self.active, index);
    }

    fn delete_in(&mut self, channel: u32, index: usize) {
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        if index >= c.clips.len() {
            return;
        }
        let meta = c.clips.remove(index);
        self.worker.delete(meta.id);
        self.forget(&[meta.id]);
        self.update_tip();
    }

    /// Clips that are gone: their id can be given to the next clip.
    fn forget(&mut self, ids: &[i64]) {
        if matches!(self.thumb, Some((id, _)) if ids.contains(&id)) {
            self.thumb = None;
        }
        if self.synced_clip.is_some_and(|id| ids.contains(&id)) {
            // The clipboard keeps the text, but it's no longer a clip.
            self.synced_clip = None;
        }
        for &id in ids {
            self.edits.forget(edit::Target::Clip(id));
        }
    }

    /// Clips the worker deleted to stay within `max_clips`.
    fn removed(&mut self, ids: &[i64]) {
        for c in &mut self.channels {
            c.clips.retain(|m| !ids.contains(&m.id));
        }
        self.forget(ids);
        self.update_tip();
    }

    // Channels.

    /// Makes `channel` the active one, outside paste mode.
    fn switch_to(&mut self, hwnd: HWND, channel: u32) {
        self.pit_return = None;
        self.active = channel;
        self.update_tip();
        dlog!("channel {channel} is active");
        let text = strings::channel_active_toast(channel, self.name(channel));
        self.show_toast(hwnd, &text, TOAST_MS * 2);
    }

    /// Adds a channel after the last, named by its number as in the original.
    fn new_channel(&mut self) -> u32 {
        let id = self.count();
        let name = id.to_string();
        self.channels.push(Channel { name: name.clone(), clips: Vec::new() });
        self.worker.add_channel(id, name);
        id
    }

    /// Action Mode 0-9: switch to channel `n`, or make it if it is the next.
    fn action_channel(&mut self, hwnd: HWND, n: u32) {
        if n > self.count() {
            let text = strings::channel_missing_toast(n, self.count());
            self.show_toast(hwnd, &text, ERROR_TOAST_MS);
            return;
        }
        if n == self.count() {
            self.new_channel();
        }
        self.switch_to(hwnd, n);
    }

    /// The channel chooser closed on `to` (`None` = a new channel): move or
    /// copy clip `id` there.
    fn move_or_copy(&mut self, hwnd: HWND, id: i64, to: Option<u32>, copy: bool) {
        let Some((from, index)) = self.find(id) else {
            self.show_toast(hwnd, &strings::paste_failed_toast("the clip is no longer stored"), ERROR_TOAST_MS);
            return;
        };
        let to = to.filter(|&t| t < self.count()).unwrap_or_else(|| self.new_channel());
        if copy {
            self.worker.copy_clip(id, to);
            self.pm.clip_inserted(to);
        } else if from == to {
            self.move_to_front_local(to, id);
            self.worker.move_to_front(to, id);
        } else {
            // Paste mode already moved its start position past it.
            self.channels[from as usize].clips.remove(index);
            self.worker.move_clip(id, to);
            self.pm.clip_inserted(to);
        }
        self.update_tip();
        let text = strings::moved_toast(self.name(to), copy);
        self.show_toast(hwnd, &text, TOAST_MS * 2);
    }

    /// The Rename window closed with `name` for `channel`.
    fn rename(&mut self, hwnd: HWND, channel: u32, name: &str) {
        let name = model::channel_name(channel, name);
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        if c.name == name {
            return;
        }
        c.name = name.clone();
        self.worker.rename_channel(channel, name.clone());
        self.update_tip();
        self.show_toast(hwnd, &strings::renamed_toast(channel, &name), TOAST_MS * 2);
    }

    /// PitSwap: to the channel named "pit", or back to where it came from.
    fn pitswap(&mut self, hwnd: HWND) {
        if let Some(back) = self.pit_return.take() {
            if back < self.count() {
                self.active = back;
                self.update_tip();
                let text = strings::pitswap_off_toast(self.name(back));
                self.show_toast(hwnd, &text, TOAST_MS * 2);
            }
            return;
        }
        let text = match model::find_pit(self.channels.iter().map(|c| c.name.as_str())) {
            None => strings::PITSWAP_NO_PIT.to_string(),
            Some(pit) if pit == self.active => strings::pitswap_here_toast(self.name(pit)),
            Some(pit) => {
                self.pit_return = Some(self.active);
                self.active = pit;
                self.update_tip();
                strings::pitswap_on_toast(self.name(pit))
            }
        };
        dlog!("pitswap: channel {} is active", self.active);
        self.show_toast(hwnd, &text, TOAST_MS * 3);
    }

    /// One-time stop on, or off again.
    fn toggle_once(&mut self, hwnd: HWND) {
        let text = if self.once != 0 {
            self.once = 0;
            strings::TOAST_ONCE_OFF
        } else {
            self.once_tokens = self.once_tokens.wrapping_add(1).max(1);
            self.once = self.once_tokens;
            strings::TOAST_ONCE_ON
        };
        dlog!("one-time stop {}", if self.once != 0 { "on" } else { "off" });
        self.update_tip();
        self.show_toast(hwnd, text, TOAST_MS * 3);
    }

    // Prompts.

    /// Shows `prompt` in the preview popup and lets the hook catch its keys.
    /// `here`: at the last paste mode's place (Delete all), else per
    /// `preview_anchor`.
    fn open_prompt(&mut self, prompt: Prompt, here: bool) {
        if let Prompt::Protected { .. } = prompt {
            // As the original: a higher tone than the copy beep.
            let _ = std::thread::Builder::new().name("beep".into()).spawn(|| unsafe {
                let _ = Beep(2000, 200);
            });
        }
        if !here {
            self.pm_anchor = self.preview_anchor();
        }
        hook::set_prompt(&prompt.keys());
        self.prompt = Some(prompt);
        self.show_prompt();
    }

    fn show_prompt(&mut self) {
        let Some(prompt) = &self.prompt else { return };
        let title;
        let body;
        let mut lines: Vec<(String, u32)> = Vec::new();
        match prompt {
            Prompt::Action { keys: false } => {
                title = strings::ACTION_TITLE.to_string();
                body = strings::action_menu(self.enabled, self.once != 0);
                let names = self.channels.iter().map(|c| c.name.as_str());
                lines.push((strings::action_channels(names, self.active), popup::DIM));
            }
            Prompt::Action { keys: true } => {
                title = strings::PM_HELP_TITLE.to_string();
                body = strings::PM_HELP.to_string();
                lines.push((strings::ACTION_PM_KEYS_BACK.to_string(), popup::DIM));
            }
            Prompt::DeleteAll { channel } => {
                let c = &self.channels[*channel as usize];
                title = strings::delete_all_prompt(&c.name, c.clips.len());
                body = strings::DELETE_ALL_DETAIL.to_string();
                lines.push((strings::DELETE_ALL_KEYS.to_string(), popup::DIM));
            }
            Prompt::Protected { channel, .. } => {
                title = strings::protected_prompt(self.name(*channel));
                body = strings::PROTECTED_DETAIL.to_string();
                lines.push((strings::protected_keys(self.name(DEFAULT_CHANNEL)), popup::DIM));
            }
            Prompt::Hold { clip, .. } => {
                title = strings::HOLD_TITLE.to_string();
                body = if clip.kind == Kind::Image {
                    clip.preview.clone()
                } else {
                    strings::preview_body(&clip.preview, clip.preview.chars().count() >= capture::PREVIEW_CHARS)
                };
                let keys = strings::hold_keys(&self.settings.trigger.to_string(), self.name(self.active));
                lines.push((keys, popup::DIM));
            }
        }
        let color = if matches!(prompt, Prompt::DeleteAll { .. }) { popup::ACCENT_DELETE } else { popup::ACCENT };
        let mut items = vec![Item::Text(Block { text: &title, color, bold: true }), Item::Text(Block::plain(&body))];
        items.extend(lines.iter().map(|(t, c)| Item::Text(Block { text: t, color: *c, bold: false })));
        let anchor = self.pm_anchor;
        if let Some(p) = self.preview.as_mut() {
            p.show(&items, anchor);
        }
    }

    /// Closes the prompt; worker events that waited are handled next.
    fn close_prompt(&mut self, hwnd: HWND) -> Option<Prompt> {
        let prompt = self.prompt.take()?;
        hook::clear_prompt();
        if let Some(p) = &self.preview {
            p.hide();
        }
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_APP_WORKER, WPARAM(0), LPARAM(0));
        }
        Some(prompt)
    }

    /// A key of the open prompt.
    fn answer_prompt(&mut self, hwnd: HWND, vk: u32) -> Option<Deferred> {
        if let Some(Prompt::Action { keys }) = &mut self.prompt
            && vk == VK_F2
        {
            *keys = !*keys;
            self.show_prompt();
            return None;
        }
        let prompt = self.close_prompt(hwnd)?;
        match prompt {
            Prompt::Action { .. } => {
                dlog!("action mode: key {vk:#04x}");
                match vk {
                    0x30..=0x39 => self.action_channel(hwnd, vk - 0x30),
                    _ if (VK_NUMPAD0..=VK_NUMPAD0 + 9).contains(&vk) => self.action_channel(hwnd, vk - VK_NUMPAD0),
                    0x50 => self.pitswap(hwnd),
                    0x54 => self.toggle_once(hwnd),
                    0x44 => self.set_enabled(hwnd, !self.enabled),
                    0x52 if self.modal => self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS),
                    0x52 => {
                        return Some(Deferred::Rename {
                            channel: self.active,
                            target: unsafe { GetForegroundWindow() },
                        });
                    }
                    0x45 => return Some(Deferred::Command(Command::Settings)),
                    0x48 => return Some(Deferred::Command(Command::History)),
                    0x4F => return Some(Deferred::Command(Command::Organizer)),
                    0x42 => self.hold(hwnd),
                    0x43 => return Some(Deferred::Explorer(FromExplorer::Paths)),
                    0x58 => return Some(Deferred::Explorer(FromExplorer::Folder)),
                    0x46 => return Some(Deferred::Explorer(FromExplorer::FileData)),
                    0x4C if self.modal => self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS),
                    0x4C => return Some(Deferred::IgnoreList),
                    _ => {}
                }
            }
            Prompt::DeleteAll { channel } => {
                if vk == VK_Y {
                    self.delete_all(hwnd, channel);
                } else {
                    self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS);
                }
            }
            Prompt::Protected { clip, channel, seq } => match vk {
                VK_Y => self.worker.store(clip, channel, seq, self.history_on(channel)),
                VK_INSERT => self.worker.store(clip, DEFAULT_CHANNEL, seq, self.history_on(DEFAULT_CHANNEL)),
                _ => {
                    dlog!("capture seq {seq}: not recorded in protected channel {channel}");
                    self.show_toast(hwnd, strings::TOAST_NOT_RECORDED, TOAST_MS);
                }
            },
            Prompt::Hold { clip, seq } => match vk {
                VK_INSERT => {
                    dlog!("hold: capture seq {seq} recorded in channel {}", self.active);
                    self.worker.store(clip, self.active, seq, self.history_on(self.active));
                }
                VK_F2 if clip.kind != Kind::Text => self.show_toast(hwnd, strings::HOLD_NOT_TEXT, ERROR_TOAST_MS),
                VK_F2 if self.modal => self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS),
                VK_F2 => {
                    let text = clip.text.unwrap_or_default();
                    let target = unsafe { GetForegroundWindow() };
                    return Some(Deferred::Choose { id: None, text, pop: false, target });
                }
                _ => dlog!("hold: closed"),
            },
        }
        None
    }

    /// Action Mode, from its hotkey or the tray: opens it, or closes it if
    /// open. Not during paste mode or another prompt.
    fn action_mode(&mut self, hwnd: HWND) {
        match self.prompt {
            Some(Prompt::Action { .. }) => {
                self.close_prompt(hwnd);
            }
            Some(_) => {}
            None if self.pm.is_active() => {}
            None => {
                dlog!("action mode");
                self.open_prompt(Prompt::Action { keys: false }, false);
            }
        }
    }

    /// Incognito on or off (tray menu).
    fn toggle_incognito(&mut self, hwnd: HWND) {
        self.incognito = !self.incognito;
        dlog!("incognito {}", if self.incognito { "on" } else { "off" });
        self.update_tip();
        let text = if self.incognito { strings::TOAST_INCOGNITO_ON } else { strings::TOAST_INCOGNITO_OFF };
        self.show_toast(hwnd, text, ERROR_TOAST_MS);
    }

    /// Delete all, confirmed: every clip of `channel`, fixed ones too.
    fn delete_all(&mut self, hwnd: HWND, channel: u32) {
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        let ids: Vec<i64> = c.clips.drain(..).map(|m| m.id).collect();
        self.worker.clear(channel);
        self.pm.channel_cleared(channel);
        self.forget(&ids);
        self.update_tip();
        let text = strings::all_deleted_toast(self.name(channel), ids.len());
        self.show_toast(hwnd, &text, TOAST_MS * 2);
    }

    /// Registers the `[hotkeys]` settings, replacing what was registered.
    /// Returns a note naming the first key that another program has.
    fn register_hotkeys(&mut self, hwnd: HWND) -> Option<String> {
        let s = &self.settings;
        let keys: [(i32, Option<Hotkey>, &str); 9] = [
            (HK_ACTION_MODE, s.action_mode_key, strings::HOTKEY_ACTION_MODE),
            (HK_PITSWAP, s.pitswap_key, strings::HOTKEY_PITSWAP),
            (HK_ONE_TIME_STOP, s.one_time_stop_key, strings::HOTKEY_ONE_TIME_STOP),
            (HK_HISTORY, s.history_key, strings::HOTKEY_HISTORY),
            (HK_ORGANIZER, s.organizer_key, strings::HOTKEY_ORGANIZER),
            (HK_HOLD_CLIP, s.hold_clip_key, strings::HOTKEY_HOLD_CLIP),
            (HK_COPY_FILE_PATH, s.copy_file_path_key, strings::HOTKEY_COPY_FILE_PATH),
            (HK_COPY_FOLDER_PATH, s.copy_folder_path_key, strings::HOTKEY_COPY_FOLDER_PATH),
            (HK_COPY_FILE_DATA, s.copy_file_data_key, strings::HOTKEY_COPY_FILE_DATA),
        ];
        let mut failed = Vec::new();
        for (id, key, what) in keys {
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
            let Some(h) = key else { continue };
            let mods = HOT_KEY_MODIFIERS(h.mods) | MOD_NOREPEAT;
            match unsafe { RegisterHotKey(Some(hwnd), id, mods, h.vk) } {
                Ok(()) => dlog!("hotkey {h} for {what}"),
                Err(e) => {
                    dlog!("hotkey {h} for {what}: {e}");
                    failed.push(strings::hotkey_failed_toast(&h.to_string(), what));
                }
            }
        }
        failed.into_iter().next()
    }

    /// Makes `new` the settings in effect. `first`: at startup, when every
    /// part is applied even if unchanged. Returns notes on what failed, for
    /// the caller's toast.
    fn apply_settings(&mut self, hwnd: HWND, new: Settings, first: bool) -> Vec<String> {
        let mut notes = Vec::new();
        let old = std::mem::replace(&mut self.settings, new);
        let s = &self.settings;
        hook::set_trigger(s.trigger.vk);
        self.pm.set_preserve(s.preserve_position);
        self.pm.set_formats(s.default_format, s.cycle_formats.clone(), s.revert_format);
        let config = |s: &Settings| worker::Config {
            max_clips: s.max_clips,
            store_duplicates: s.store_duplicates,
            ignore_apps: s.ignore_apps.clone(),
            ignore_classes: s.ignore_classes.clone(),
            keep_days: s.keep_days,
            store_images: s.store_images,
        };
        if first || config(&old) != config(s) {
            self.worker.configure(config(s));
        }
        foreground::set_ignored(&s.ignore_apps, &s.ignore_classes);
        hook::set_win_shortcuts(s.win_shortcuts);
        // Every time: a key that another program had may be free now.
        notes.extend(self.register_hotkeys(hwnd));
        let s = &self.settings;
        if first || old.run_at_login != s.run_at_login {
            let exe = std::env::current_exe().map_err(|e| e.to_string());
            let data = (self.paths.mode == Mode::Override).then_some(self.paths.root.as_path());
            if let Err(e) = exe.and_then(|exe| startup::apply(s.run_at_login, &exe, data)) {
                dlog!("run at startup: {e}");
                notes.push(strings::startup_failed_toast(&e));
            }
        }
        let s = &self.settings;
        dlog!(
            "settings: trigger {}, max_clips {}, duplicates {}, toast {}, beep {}, ignore {} / {}, win shortcuts {}, \
             preserve {}, anchor {}, delay {} ms, format {} (revert {}, Z: {}), hotkeys {}, history {} days (images {}, \
             close after paste {}), run at login {}, editors {} / {}",
            s.trigger,
            s.max_clips,
            s.store_duplicates,
            s.copy_toast,
            s.copy_beep,
            s.ignore_apps.join(","),
            s.ignore_classes.join(","),
            s.win_shortcuts,
            s.preserve_position,
            s.preview_anchor.name(),
            s.preview_delay_ms,
            s.default_format.map_or(crate::formats::NONE_ID, Format::id),
            s.revert_format,
            s.cycle_formats.iter().map(|f| f.id()).collect::<Vec<_>>().join(","),
            settings::hotkeys(s).map(|(_, h)| crate::hotkey::hotkey_text(h)).join(","),
            s.keep_days,
            s.store_images,
            s.close_after_paste,
            s.run_at_login,
            s.text_editor,
            s.image_editor
        );
        notes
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
        let mut notes = self.apply_settings(hwnd, loaded.settings, false);
        if let Some(w) = loaded.warnings.first() {
            notes.insert(0, strings::settings_warning_toast(&w.to_string(), loaded.warnings.len() - 1));
        }
        if !notes.is_empty() {
            let msg = format!("{}\n{}", strings::TOAST_SETTINGS_RELOADED, notes.join("\n"));
            self.show_toast(hwnd, &msg, ERROR_TOAST_MS);
        } else if !quiet {
            self.show_toast(hwnd, strings::TOAST_SETTINGS_RELOADED, TOAST_MS * 2);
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
        let notes = self.apply_settings(hwnd, new, false);
        if !notes.is_empty() {
            self.show_toast(hwnd, &notes.join("\n"), ERROR_TOAST_MS);
        }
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

/// Channel `c` after channels `a` and `b` swapped places.
fn swapped(c: u32, a: u32, b: u32) -> u32 {
    if c == a {
        b
    } else if c == b {
        a
    } else {
        c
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
    let channels = load_channels(&store).map_err(|e| format!("cannot read the clips: {e}"))?;
    for (i, c) in channels.iter().enumerate() {
        dlog!("channel {i}: {} clips", c.clips.len());
    }
    let (settings, settings_stamp, settings_note) = load_settings(&paths);
    // Files of edits from a run that didn't end cleanly.
    edit::clean();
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
        let exit_requested = RegisterWindowMessageW(EXIT_MESSAGE);
        EXIT_REQUESTED.store(exit_requested, Ordering::Relaxed);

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
        // (Explorer, a second instance or the setup at a lower integrity
        // level than the UI-access copy).
        for m in [taskbar_created, WM_APP_ANOTHER_INSTANCE, exit_requested] {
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
        worker.probe(DEFAULT_CHANNEL);
        let toast = Popup::new(hinst).inspect_err(|e| dlog!("popup window: {e}")).ok();
        let preview = Popup::new(hinst).inspect_err(|e| dlog!("preview window: {e}")).ok();

        let mut tray = Tray::new(hwnd, hinst);
        tray.set_tip(strings::tray_tip(&channels[0].name, channels[0].clips.len()));
        if !tray.add() {
            SetTimer(Some(hwnd), TIMER_TRAY_RETRY, TRAY_RETRY_MS, None);
        }
        SetTimer(Some(hwnd), TIMER_SETTINGS_POLL, SETTINGS_POLL_MS, None);
        SetTimer(Some(hwnd), TIMER_HISTORY_TRIM, HISTORY_TRIM_MS, None);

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
                channels,
                active: DEFAULT_CHANNEL,
                pit_return: None,
                incognito: false,
                search: None,
                once: 0,
                once_tokens: 0,
                prompt: None,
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
                edits: edit::Edits::default(),
                hold_pending: false,
                native_copy: None,
                watchdog: Watchdog::default(),
                hook: hook.ok(),
                fg_watch: Some(fg_watch),
                worker,
            })
        });
        with_app(|a| {
            // The worker gets its settings before anything is captured.
            let mut notes = a.apply_settings(hwnd, settings, true);
            notes.splice(0..0, settings_note);
            notes.extend(hook_error.map(|e| format!("{e}\nPaste mode is off.")));
            if !notes.is_empty() {
                a.show_toast(hwnd, &notes.join("\n"), ERROR_TOAST_MS);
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

        // Dropping the app removes the tray icon and stops the threads; the
        // worker has read the last saves of edits by then.
        APP.with(|cell| cell.borrow_mut().take());
        edit::clean();
        Ok(msg.wParam.0 as i32)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            // Restarting the timer collapses a burst of changes into one read.
            if with_app(|a| a.enabled || a.hold_pending).unwrap_or(true) {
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
        // A window of its own: opened with the app state released.
        WM_HOTKEY if wparam.0 as i32 == HK_HISTORY => {
            run_command(hwnd, Command::History);
            LRESULT(0)
        }
        WM_HOTKEY if wparam.0 as i32 == HK_ORGANIZER => {
            run_command(hwnd, Command::Organizer);
            LRESULT(0)
        }
        WM_HOTKEY if matches!(wparam.0 as i32, HK_COPY_FILE_PATH | HK_COPY_FOLDER_PATH | HK_COPY_FILE_DATA) => {
            let what = match wparam.0 as i32 {
                HK_COPY_FILE_PATH => FromExplorer::Paths,
                HK_COPY_FOLDER_PATH => FromExplorer::Folder,
                _ => FromExplorer::FileData,
            };
            run_deferred(hwnd, Deferred::Explorer(what));
            LRESULT(0)
        }
        WM_HOTKEY => {
            with_app(|a| match wparam.0 as i32 {
                HK_ACTION_MODE => a.action_mode(hwnd),
                HK_PITSWAP if !a.pm.is_active() => a.pitswap(hwnd),
                HK_ONE_TIME_STOP => a.toggle_once(hwnd),
                HK_HOLD_CLIP => a.hold(hwnd),
                _ => {}
            });
            LRESULT(0)
        }
        WM_APP_WORKER => {
            on_worker(hwnd);
            LRESULT(0)
        }
        WM_APP_SEARCH => {
            if let Some(d) = with_app(|a| a.on_search(hwnd, wparam.0)).flatten() {
                run_deferred(hwnd, d);
            }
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
                        if matches!(a.prompt, Some(Prompt::Action { .. })) {
                            a.close_prompt(hwnd);
                        }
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
                // Saves not yet seen go to the worker, which reads them
                // before it stops.
                a.poll_edits(hwnd);
                hook::clear_prompt();
                for id in HK_ALL {
                    unsafe {
                        let _ = UnregisterHotKey(Some(hwnd), id);
                    }
                }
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
        // `--exit` (the setup): as Exit in the tray menu.
        m if m != 0 && m == EXIT_REQUESTED.load(Ordering::Relaxed) => {
            dlog!("asked to exit (--exit)");
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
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
            with_app(|a| a.clipboard_changed(hwnd));
        }
        TIMER_EDIT => {
            with_app(|a| a.poll_edits(hwnd));
        }
        TIMER_HOLD => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_HOLD);
            }
            with_app(|a| {
                if std::mem::take(&mut a.hold_pending) {
                    dlog!("hold: nothing was copied");
                    a.show_toast(hwnd, strings::TOAST_HOLD_NOTHING, ERROR_TOAST_MS);
                }
            });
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
                with_app(|a| {
                    if a.search.is_none() {
                        a.abort_pm(hwnd, "Ctrl is up but its release was missed");
                    }
                });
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
                if a.pm.is_active() && a.search.is_none() {
                    a.pm_shown = true;
                    if let Some(v) = a.pm_view {
                        a.show_preview(v);
                    }
                }
            });
        }
        TIMER_SEARCH_SHOW => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_SEARCH_SHOW);
            }
            with_app(|a| {
                if let Some(s) = &a.search {
                    s.sbox.show();
                    a.show_search();
                }
            });
        }
        TIMER_HISTORY_TRIM => {
            with_app(|a| a.worker.trim_history());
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

/// Drains the worker's events, except while paste mode or a prompt is open:
/// a new clip would shift the clips under the cursor, and a protected
/// channel's question would replace the prompt. `end_pm` and `close_prompt`
/// ask again afterwards.
fn on_worker(hwnd: HWND) {
    with_app(|a| {
        while !a.pm.is_active() && a.prompt.is_none() {
            let Some(event) = a.worker.try_event() else { break };
            match event {
                Event::Added { meta, seq, order } => {
                    if matches!(a.thumb, Some((id, _)) if id == meta.id) {
                        a.thumb = None;
                    }
                    a.sync(seq, Some(meta.id));
                    let ch = meta.channel;
                    let Some(c) = a.channels.get_mut(ch as usize) else { continue };
                    c.clips.insert(0, meta);
                    // Fixed clips kept their places.
                    if let Some(order) = order {
                        model::sort_by_ids(&mut c.clips, &order);
                    }
                    a.pm.clip_added(ch);
                    a.update_tip();
                    if a.settings.copy_toast {
                        let text = strings::copied_toast(a.name(ch));
                        a.show_toast(hwnd, &text, TOAST_MS);
                    }
                    if a.settings.copy_beep {
                        copy_beep();
                    }
                }
                Event::Synced { seq, clip } => a.sync(seq, clip),
                Event::Reordered { channel, order } => {
                    if let Some(c) = a.channels.get_mut(channel as usize) {
                        model::sort_by_ids(&mut c.clips, &order);
                    }
                }
                Event::Loaded { channel, clips } => {
                    if let Some(c) = a.channels.get_mut(channel as usize) {
                        c.clips = clips;
                    }
                    a.update_tip();
                }
                Event::Removed(ids) => a.removed(&ids),
                Event::Confirm { clip, channel, seq } => {
                    a.open_prompt(Prompt::Protected { clip, channel, seq }, false);
                }
                Event::OnceUsed(token) => {
                    if token == a.once {
                        a.once = 0;
                        a.update_tip();
                        a.show_toast(hwnd, strings::TOAST_ONCE_USED, TOAST_MS * 3);
                    }
                }
                Event::HistoryAdded => history_dlg::notify(false),
                Event::HistoryRemoved => history_dlg::notify(true),
                Event::Failed(e) => a.show_toast(hwnd, &strings::save_failed_toast(&e), ERROR_TOAST_MS),
                Event::Held { clip, seq } => {
                    dlog!("hold: capture seq {seq} held");
                    a.open_prompt(Prompt::Hold { clip, seq }, false);
                }
                Event::Edited(meta) => a.edited(hwnd, meta),
                Event::EditFailed(e) => a.edit_failed(hwnd, &e),
            }
            // The Organizer shows the clips.
            organizer_dlg::notify();
        }
    });
}

/// Every channel with its clips. Channel ids have no gaps; one missing from
/// the table (it shouldn't be) is added, so clips can go into it.
fn load_channels(store: &Store) -> crate::store::sqlite::Result<Vec<Channel>> {
    let stored = store.channels()?;
    let last = stored.iter().map(|&(id, _)| id).max().unwrap_or(0);
    let mut out = Vec::new();
    for id in 0..=last {
        let name = match stored.iter().find(|&&(i, _)| i == id) {
            Some((_, n)) => model::channel_name(id, n),
            None => {
                let n = id.to_string();
                store.add_channel(id, &n)?;
                n
            }
        };
        out.push(Channel { name, clips: store.list_channel(id)? });
    }
    Ok(out)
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
        Deferred::Channel { id, header, copy, target } => {
            let Some((labels, active)) = with_app(|a| {
                let mut labels: Vec<String> =
                    a.channels.iter().enumerate().map(|(i, c)| strings::channel_label(i as u32, &c.name)).collect();
                labels.push(strings::new_channel_label(a.count()));
                (labels, a.active as usize)
            }) else {
                return;
            };
            // The next channel, or a new one when there is only this one.
            let select = (active + 1) % (labels.len() - 1).max(1);
            let select = if labels.len() == 2 { 1 } else { select };
            let title = if copy { strings::CHOOSE_COPY_TITLE } else { strings::CHOOSE_MOVE_TITLE };
            let chosen = channel_dlg::show(hinst, title, &strings::choose_prompt(&header, copy), &labels, select);
            foreground::give_back(target);
            with_app(|a| {
                a.modal = false;
                match chosen {
                    // The last item is "a new channel".
                    Some(i) => {
                        let to = (i + 1 < labels.len()).then_some(i as u32);
                        a.move_or_copy(hwnd, id, to, copy);
                    }
                    None => a.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS),
                }
            });
        }
        Deferred::Rename { channel, target } => {
            let Some(name) = with_app(|a| a.name(channel).to_string()) else { return };
            let new = tags_dlg::ask(hinst, strings::RENAME_TITLE, &strings::rename_prompt(channel, &name), &name);
            foreground::give_back(target);
            with_app(|a| {
                a.modal = false;
                if let Some(n) = new {
                    a.rename(hwnd, channel, &n);
                }
            });
        }
        Deferred::Command(cmd) => {
            with_app(|a| a.modal = false);
            run_command(hwnd, cmd);
        }
        Deferred::Edit(start) => {
            with_app(|a| a.modal = false);
            launch_edit(hwnd, start);
        }
        Deferred::Explorer(what) => {
            with_app(|a| a.modal = false);
            let got = explorer_query(unsafe { GetForegroundWindow() }, what);
            with_app(|a| a.copy_from_explorer(hwnd, what, got));
        }
        Deferred::IgnoreList => {
            let Some(lists) = with_app(|a| (a.settings.ignore_apps.clone(), a.settings.ignore_classes.clone())) else {
                return;
            };
            let new = ignore_dlg::show(hinst, None, &lists);
            with_app(|a| {
                a.modal = false;
                if let Some((apps, classes)) = new.filter(|n| *n != lists) {
                    dlog!("ignore list: {} programs, {} window classes", apps.len(), classes.len());
                    let s = Settings { ignore_apps: apps, ignore_classes: classes, ..a.settings.clone() };
                    a.save_settings(hwnd, s);
                    a.show_toast(hwnd, strings::TOAST_IGNORE_SAVED, TOAST_MS * 2);
                }
            });
        }
    }
}

/// UTF-8 with a BOM, so editors that would guess another code page don't.
fn text_file_bytes(text: &str) -> Vec<u8> {
    let mut v = vec![0xEF, 0xBB, 0xBF];
    v.extend_from_slice(text.as_bytes());
    v
}

/// Starts the editor of a prepared edit, with the app state released (the
/// shell may run a message loop), and watches its file.
fn launch_edit(hwnd: HWND, s: EditStart) {
    let launched = edit::launch(&s.editor, &s.path);
    with_app(|a| match launched {
        Ok(process) => {
            a.edits.watch(s.target, s.path, s.image, process);
            unsafe { SetTimer(Some(hwnd), TIMER_EDIT, EDIT_POLL_MS, None) };
            a.show_toast(hwnd, &strings::edit_started_toast(&s.what, &s.editor), ERROR_TOAST_MS);
        }
        Err(e) => a.edit_failed(hwnd, &e),
    });
}

/// Asks File Explorer `w` for paths: the selected ones, or its folder's.
/// Outside the app state: COM calls into Explorer run a message loop.
fn explorer_query(w: HWND, what: FromExplorer) -> Result<Vec<String>, String> {
    if explorer::kind(w).is_none() {
        return Err(strings::EXPLORER_ONLY.into());
    }
    match what {
        FromExplorer::Folder => explorer::folder_path(w)?.map(|f| vec![f]).ok_or_else(|| strings::NO_FOLDER.into()),
        _ => explorer::selected_paths(w),
    }
}

/// The app's side of the Channel Organizer. Its calls come from the
/// Organizer's modal loop, with the app state released.
struct OrgHost {
    hwnd: HWND,
}

impl organizer_dlg::Host for OrgHost {
    fn snapshot(&mut self) -> organizer_dlg::Snapshot {
        with_app(|a| organizer_dlg::Snapshot {
            channels: a.channels.iter().map(|c| (c.name.clone(), c.clips.clone())).collect(),
            active: a.active,
        })
        .unwrap_or_default()
    }

    fn payload(&mut self, id: i64) -> Result<crate::store::Payload, String> {
        with_app(|a| a.clip_payload(id)).unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))
    }

    fn act(&mut self, r: organizer_dlg::Request) -> Result<(), String> {
        use organizer_dlg::Request as R;
        let hwnd = self.hwnd;
        dlog!("organizer: {r:?}");
        match r {
            R::Edit(id) => {
                let start = with_app(|a| {
                    let (ch, i) = a.find(id).ok_or(strings::EDIT_GONE)?;
                    let what = strings::edit_clip_name(a.name(ch), i + 1);
                    let content = a.clip_edit_bytes(id);
                    a.prepare_edit(edit::Target::Clip(id), content, what)
                })
                .unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))?;
                launch_edit(hwnd, start);
                Ok(())
            }
            R::Paste(id) => {
                let target = foreground::last_other().ok_or(strings::NO_PASTE_TARGET)?;
                with_app(|a| a.put_on_clipboard(hwnd, id, None)).unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))?;
                foreground::give_back(target);
                paste::send_ctrl_v(false)
            }
            r => with_app(|a| a.organizer_request(hwnd, r)).unwrap_or_else(|| Err(strings::TOAST_BUSY.into())),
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

/// Writes an exported clip or history entry to the Documents folder.
pub(crate) fn export_file(ext: &str, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    write_export(&documents_folder()?, ext, bytes)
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
            let state = with_app(|a| MenuState {
                enabled: a.enabled,
                run_at_login: a.settings.run_at_login,
                incognito: a.incognito,
            });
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
            // max_clips limits channel 0; fewer days delete history entries.
            let Some((hinst, current, clips, history)) = with_app(|a| {
                let history = a
                    .reader()
                    .and_then(|r| r.history_times().map_err(|e| e.to_string()))
                    .inspect_err(|e| dlog!("history: {e}"))
                    .unwrap_or_default();
                (a.hinst, a.settings.clone(), a.channels[DEFAULT_CHANNEL as usize].clips.len(), history)
            }) else {
                return;
            };
            if let Choice::Save(new) = settings_dlg::show(hinst, &current, clips, &history) {
                with_app(|a| a.save_settings(hwnd, *new));
            }
        }
        Command::OpenDataFolder => {
            if let Some(dir) = with_app(|a| a.paths.data_dir()) {
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = launch::open(&dir.to_string_lossy(), None) {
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
        Command::ActionMode => {
            with_app(|a| a.action_mode(hwnd));
        }
        Command::History => {
            if history_dlg::focus_if_open() {
                return;
            }
            let Some((hinst, db, close, keep_days)) =
                with_app(|a| (a.hinst, a.paths.db_file(), a.settings.close_after_paste, a.settings.keep_days))
            else {
                return;
            };
            if keep_days == 0 {
                with_app(|a| a.show_toast(hwnd, strings::TOAST_NO_HISTORY, ERROR_TOAST_MS));
                return;
            }
            let mut handler = |r: Request| history_request(hwnd, r);
            if let Err(e) = history_dlg::show(hinst, &db, close, &mut handler) {
                dlog!("history: {e}");
                with_app(|a| a.show_toast(hwnd, &strings::history_failed(&e), ERROR_TOAST_MS));
            }
        }
        Command::ToggleIncognito => {
            with_app(|a| a.toggle_incognito(hwnd));
        }
        Command::Organizer => {
            if organizer_dlg::focus_if_open() {
                return;
            }
            let Some(hinst) = with_app(|a| a.hinst) else { return };
            let mut host = OrgHost { hwnd };
            if let Err(e) = organizer_dlg::show(hinst, &mut host) {
                dlog!("organizer: {e}");
                with_app(|a| a.show_toast(hwnd, &e, ERROR_TOAST_MS));
            }
        }
        Command::Exit => unsafe {
            let _ = DestroyWindow(hwnd);
        },
    }
}

/// What the History window asks for. Runs while the window's modal loop
/// is in charge, with the app state released.
fn history_request(hwnd: HWND, r: Request) -> Result<(), String> {
    match r {
        Request::Paste(p) => {
            let target = foreground::last_other().ok_or(strings::NO_PASTE_TARGET)?;
            // Not a recorded clip: paste mode shows it as the clipboard.
            clipboard::write_payload(Some(hwnd), p)?;
            foreground::give_back(target);
            paste::send_ctrl_v(false)
        }
        Request::Copy(p) => {
            clipboard::write_payload(Some(hwnd), p)?;
            // Recorded like a copy made in another program.
            with_app(|a| a.worker.capture(Target { own: true, ..a.capture_target() }));
            Ok(())
        }
        Request::Hold(p) => {
            clipboard::write_payload(Some(hwnd), p)?;
            with_app(|a| a.worker.capture(Target { own: true, hold: true, ..a.capture_target() }));
            Ok(())
        }
        Request::Edit(id, text) => {
            let start = with_app(|a| {
                let content = Ok((false, text_file_bytes(text)));
                a.prepare_edit(edit::Target::History(id), content, strings::EDIT_HISTORY_NAME.to_string())
            })
            .unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))?;
            launch_edit(hwnd, start);
            Ok(())
        }
        Request::Delete(ids) => {
            with_app(|a| a.worker.delete_history(ids));
            Ok(())
        }
        Request::Clear => {
            with_app(|a| a.worker.clear_history());
            Ok(())
        }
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
