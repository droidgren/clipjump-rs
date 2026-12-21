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
//!
//! This file holds the state, the window and its timers. `App`'s other
//! methods are in the child modules, one per part: `pastemode`, `search`,
//! `channels`, `prompt`, `settings_apply` and `commands` (the tray menu and
//! the tools).

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::{AddClipboardFormatListener, COPYDATASTRUCT, RemoveClipboardFormatListener};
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
    WM_COPYDATA, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_SETTINGCHANGE, WM_TIMER, WM_WTSSESSION_CHANGE,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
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
use crate::search_box::{self, SearchBox};
use crate::settings::{self, Settings, Stamp};
use crate::settings_dlg::{self, Choice};
use crate::store::{self, Store, upkeep};
use crate::tray::{Command, MenuState, Tray};
use crate::worker::{self, Event, Target, Worker};
use crate::{
    about, capture, caret, channel_dlg, dlog, edit, explorer, file_dlg, foreground, ignore_dlg, launch, organizer_dlg,
    paste, remote, startup, strings, tags_dlg, update,
};

mod channels;
mod commands;
mod pastemode;
mod prompt;
mod search;
mod settings_apply;

use channels::swapped;
pub(crate) use commands::export_file;
use commands::*;
use prompt::*;
use search::*;
use settings_apply::*;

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
/// Posted by About's "Check for updates..." link; wParam is
/// `Command::CheckUpdates` (no other command is taken this way).
pub const WM_APP_COMMAND: u32 = WM_APP + 6;
/// Posted by the update check's thread; lParam is its result (`update::take`).
const WM_APP_UPDATE: u32 = WM_APP + 7;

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
/// The hourly tidy-up: old history entries, clips past their channel's age
/// limit, expired copies from sensitive programs.
const TIMER_TIDY: usize = 9;
const TIDY_MS: u32 = 60 * 60 * 1000;
/// Copies from sensitive programs are looked at this often.
const TIMER_EXPIRE: usize = 13;
const EXPIRE_MS: u32 = 30_000;
/// While edits are watched: looks for saved files.
const TIMER_EDIT: usize = 10;
const EDIT_POLL_MS: u32 = 1000;
/// Hold clip: how long to wait for the copy it asked for.
const TIMER_HOLD: usize = 11;
const HOLD_WAIT_MS: u32 = 1500;
/// With `win_shortcuts`, a clipboard change this soon after Ctrl+C or Ctrl+X
/// isn't recorded.
const NATIVE_COPY_MS: u32 = 1000;
/// An update check's result waits while paste mode, a search or a prompt is
/// open; this timer looks again.
const TIMER_UPDATE_SHOW: usize = 12;
const UPDATE_SHOW_MS: u32 = 500;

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
const HK_DISABLE: i32 = 10;
const HK_INCOGNITO: i32 = 11;
/// Quick paste: `HK_QUICK + n` for the modifiers with digit n, and
/// `HK_QUICK_NUMPAD + n` with numpad n (n = 1 to 9).
const HK_QUICK: i32 = 20;
const HK_QUICK_NUMPAD: i32 = 30;
const HK_QUICK_ALL: [i32; 18] = {
    let mut ids = [0; 18];
    let mut n = 0;
    while n < 9 {
        ids[n] = HK_QUICK + 1 + n as i32;
        ids[9 + n] = HK_QUICK_NUMPAD + 1 + n as i32;
        n += 1;
    }
    ids
};
const HK_ALL: [i32; 11] = [
    HK_ACTION_MODE,
    HK_PITSWAP,
    HK_ONE_TIME_STOP,
    HK_HISTORY,
    HK_ORGANIZER,
    HK_HOLD_CLIP,
    HK_COPY_FILE_PATH,
    HK_COPY_FOLDER_PATH,
    HK_COPY_FILE_DATA,
    HK_DISABLE,
    HK_INCOGNITO,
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
    /// As stored; channel 0's are the settings instead (`App::limits`).
    limits: model::Limits,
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
    /// The Organizer's Ctrl+O: the clip to open paste mode on once it closes.
    org_open_pm: Option<i64>,
    /// Check for updates: running, and its result if it waits to be shown.
    update_checking: bool,
    update_result: Option<update::Outcome>,
    /// The database's size when Compact was asked for.
    compact_before: u64,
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

    /// A channel's limits; channel 0's are the settings.
    fn limits(&self, channel: u32) -> model::Limits {
        if channel == DEFAULT_CHANNEL {
            model::Limits { max_clips: self.settings.max_clips, max_age_days: self.settings.max_age_days }
        } else {
            self.channels.get(channel as usize).map(|c| c.limits).unwrap_or_default()
        }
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
        // 0: a clip stored without touching the clipboard (`--add`, New clip).
        if seq == 0 {
            return;
        }
        if self.synced_seq == 0 || seq.wrapping_sub(self.synced_seq) as i32 >= 0 {
            self.synced_seq = seq;
            self.synced_clip = clip;
            self.synced_format = None;
        }
    }

    // Search-paste mode.

    // Editing clips.

    // Hold clip and copies from File Explorer.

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

    // The Channel Organizer.

    // Channels.

    // Prompts.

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
/// `note`: shown as a toast once running (a restore that finished or not).
pub fn run(paths: Paths, store: Store, note: Option<String>) -> Result<i32, String> {
    let (settings, settings_stamp, settings_note) = load_settings(&paths);
    if !settings.keep_session {
        // The original's Keep_Session=0: a new session starts with only the
        // fixed clips of channel 0.
        match store.clear_unfixed(DEFAULT_CHANNEL) {
            Ok(ids) => {
                dlog!("keep_session is off: {} clips of channel 0 deleted", ids.len());
                if !ids.is_empty() {
                    let _ = store.checkpoint().inspect_err(|e| dlog!("checkpoint: {e}"));
                }
            }
            Err(e) => dlog!("keep_session: {e}"),
        }
    }
    let channels = load_channels(&store).map_err(|e| format!("cannot read the clips: {e}"))?;
    for (i, c) in channels.iter().enumerate() {
        dlog!("channel {i}: {} clips", c.clips.len());
    }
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
        SetTimer(Some(hwnd), TIMER_TIDY, TIDY_MS, None);
        SetTimer(Some(hwnd), TIMER_EXPIRE, EXPIRE_MS, None);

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
                org_open_pm: None,
                update_checking: false,
                update_result: None,
                compact_before: 0,
                hook: hook.ok(),
                fg_watch: Some(fg_watch),
                worker,
            })
        });
        with_app(|a| {
            // The worker gets its settings before anything is captured.
            let mut notes = a.apply_settings(hwnd, settings, true);
            notes.splice(0..0, settings_note);
            notes.splice(0..0, note);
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
        WM_HOTKEY if HK_QUICK_ALL.contains(&(wparam.0 as i32)) => {
            let n = (wparam.0 as i32 - HK_QUICK) % (HK_QUICK_NUMPAD - HK_QUICK);
            with_app(|a| a.quick_paste(hwnd, n as u32));
            LRESULT(0)
        }
        // A command from the command line (`remote`): the answer is its code.
        WM_COPYDATA => LRESULT(on_copy_data(hwnd, lparam)),
        // Windows' light or dark apps setting changed: "system" follows it.
        WM_SETTINGCHANGE if crate::theme::is_color_change(lparam) => {
            // The popups follow in their next drawing; open dialogs now.
            if crate::theme::refresh() {
                dlog!("Windows' app mode changed: dark {}", crate::theme::is_dark());
                crate::theme::apply_open_dialogs();
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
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
                // Works while disabled too: RegisterHotKey doesn't care.
                HK_DISABLE => a.set_enabled(hwnd, !a.enabled),
                HK_INCOGNITO => a.toggle_incognito(hwnd),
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
        WM_APP_COMMAND => {
            if wparam.0 == Command::CheckUpdates as usize {
                run_command(hwnd, Command::CheckUpdates);
            }
            LRESULT(0)
        }
        WM_APP_UPDATE => {
            // SAFETY: posted by `update::start`, taken once here.
            let outcome = unsafe { update::take(lparam) };
            with_app(|a| {
                a.update_checking = false;
                a.update_result = Some(outcome);
            });
            show_update(hwnd);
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
                for id in HK_ALL.into_iter().chain(HK_QUICK_ALL) {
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

/// `WM_COPYDATA`: runs a command from the command line and returns
/// `remote::REPLY_BASE` plus its exit code; 0 for data that isn't ours.
fn on_copy_data(hwnd: HWND, lparam: LPARAM) -> isize {
    // SAFETY: Windows hands over a valid COPYDATASTRUCT for this call only.
    let Some(cds) = (unsafe { (lparam.0 as *const COPYDATASTRUCT).as_ref() }) else { return 0 };
    if cds.dwData != remote::MAGIC {
        return 0;
    }
    let data: &[u16] = if cds.lpData.is_null() || cds.cbData < 2 {
        &[]
    } else {
        // SAFETY: cbData bytes at lpData, read only while this message is handled.
        unsafe { std::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2) }
    };
    let code = match remote::decode(data) {
        Some(cmd) => {
            dlog!("command line: {}", cmd.describe());
            with_app(|a| a.remote(hwnd, cmd)).unwrap_or(remote::NOT_NOW)
        }
        None => {
            dlog!("command line: data not understood");
            remote::BAD_ARGS
        }
    };
    if code != remote::OK {
        dlog!("command line: exit code {code}");
    }
    remote::REPLY_BASE + code as isize
}

fn on_timer(hwnd: HWND, id: usize) {
    match id {
        TIMER_UPDATE_SHOW => show_update(hwnd),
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
        TIMER_TIDY => {
            with_app(|a| a.worker.tidy());
        }
        TIMER_EXPIRE => {
            with_app(|a| a.worker.expire());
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
                Event::NotRecorded(why) => {
                    a.show_toast(hwnd, &strings::not_recorded_toast(why), ERROR_TOAST_MS);
                }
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
                Event::Compacted(Ok(())) => {
                    let after = upkeep::size_on_disk(&a.paths.db_file());
                    a.show_toast(hwnd, &strings::compacted_toast(a.compact_before, after), TOAST_MS * 3);
                }
                Event::Compacted(Err(e)) => a.show_toast(hwnd, &strings::compact_failed_toast(&e), ERROR_TOAST_MS),
                Event::BackedUp(path, Ok(())) => {
                    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
                    a.show_toast(hwnd, &strings::backed_up_toast(&path.display().to_string(), size), ERROR_TOAST_MS);
                }
                Event::BackedUp(_, Err(e)) => a.show_toast(hwnd, &strings::backup_failed(&e), ERROR_TOAST_MS),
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
    let limits = store.channel_limits()?;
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
        let limits = limits.get(id as usize).copied().unwrap_or_default();
        out.push(Channel { name, clips: store.list_channel(id)?, limits });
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

/// Plays the copy tone of the original Clipjump (AHK `SoundBeep, 1500, 150`).
/// `Beep` plays through the sound card whatever the sound scheme, unlike
/// `MessageBeep`, which is silent under "No Sounds". It blocks for the
/// tone's length, so it runs on a thread of its own.
fn copy_beep() {
    let _ = std::thread::Builder::new().name("beep".into()).spawn(|| unsafe {
        let _ = Beep(1500, 150);
    });
}
