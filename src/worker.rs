//! The worker thread (PLAN.md §5.3): clipboard reads, image encoding and
//! database writes, off the UI thread.
//!
//! The UI thread sends jobs; the worker answers with events on a channel and
//! posts a message to the app window so the UI thread drains them.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::capture::{self, Ctx, Header, ImageClip, NeverRecord, Skip};
use crate::clipboard::{self, Read};
use crate::dlog;
use crate::imaging::{self, Pixels};
use crate::model::{self, ClipMeta, DEFAULT_CHANNEL, Hash, Kind, Limits, NewClip};
use crate::store::Store;

/// The settings the worker uses (the `[capture]` section).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Channel 0's limits (`max_clips`, `max_age_days`); 0 = none.
    pub limits: Limits,
    pub store_duplicates: bool,
    /// Copies their program marks as private aren't recorded.
    pub skip_private: bool,
    pub ignore_apps: Vec<String>,
    pub ignore_classes: Vec<String>,
    /// Text copies matching one of these regexes aren't recorded; they were
    /// checked when the settings were read.
    pub never_record: Vec<String>,
    pub skip_card_numbers: bool,
    /// Copies made in these programs are deleted after `sensitive_minutes`
    /// and never go into the history.
    pub sensitive_apps: Vec<String>,
    /// The same for copies made while the window in front has a title
    /// containing one of these.
    pub sensitive_titles: Vec<String>,
    /// And for copies made in a browser's extension popup.
    pub sensitive_browser_popups: bool,
    pub sensitive_minutes: u32,
    /// Days history entries are kept; 0 = none (`[history]`).
    pub keep_days: u32,
    pub store_images: bool,
}

impl Default for Config {
    /// Until the settings arrive: copies marked private are skipped.
    fn default() -> Config {
        Config {
            limits: Limits::default(),
            store_duplicates: false,
            skip_private: true,
            ignore_apps: Vec::new(),
            ignore_classes: Vec::new(),
            never_record: Vec::new(),
            skip_card_numbers: false,
            sensitive_apps: Vec::new(),
            sensitive_titles: Vec::new(),
            sensitive_browser_popups: false,
            sensitive_minutes: 0,
            keep_days: 0,
            store_images: false,
        }
    }
}

/// Where a copy goes, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub channel: u32,
    /// A protected channel: ask (`Event::Confirm`) instead of recording.
    pub protected: bool,
    /// One-time stop: a token other than 0 skips the next copy, once per token.
    pub once: u32,
    /// Add the copy to the history too (not in incognito, the pit channel, or
    /// with `keep_days` 0).
    pub history: bool,
    /// Record it even though Clipjump Rust put it on the clipboard (Copy in
    /// the History window).
    pub own: bool,
    /// Hold clip: read it but don't record it (`Event::Held`).
    pub hold: bool,
}

enum Job {
    /// New settings; also applies every channel's limits.
    Configure(Config),
    /// A channel's limits (not channel 0's, which are in `Config`).
    SetLimits(u32, Limits),
    /// Read the clipboard and record it.
    Capture(Target),
    /// Read the clipboard only to learn whether it holds the newest clip of
    /// a channel.
    Probe(u32),
    /// Record a clip read earlier (a protected channel's Yes or Insert).
    Store {
        clip: Box<NewClip>,
        channel: u32,
        seq: u32,
        history: bool,
    },
    Delete(i64),
    SetFixed(i64, bool),
    SetTags(i64, String),
    /// Q in paste mode.
    MoveToFront(u32, i64),
    /// Move or copy a clip to the front of a channel.
    MoveClip(i64, u32),
    CopyClip(i64, u32),
    /// Delete all clips of a channel.
    Clear(u32),
    /// The command line's `--clear`: the clips of a channel that aren't fixed.
    ClearUnfixed(u32),
    /// Delete every clip of every channel.
    ClearAll,
    AddChannel(u32, String),
    RenameChannel(u32, String),
    DeleteHistory(Vec<i64>),
    /// The editor saved clip `id`'s file: read it and replace the clip.
    EditClip {
        id: i64,
        path: PathBuf,
        image: bool,
    },
    /// The editor saved history entry `id`'s file.
    EditHistory(i64, PathBuf),
    /// The Organizer: a channel's new order, newest first.
    SetOrder(u32, Vec<i64>),
    SwapChannels(u32, u32),
    DeleteChannel(u32),
    /// The hourly tidy-up: history entries older than `keep_days`
    /// (everything with 0), clips past their channel's age limit, and
    /// copies from sensitive programs whose time is up.
    Tidy,
    /// Delete the copies from sensitive programs whose time is up.
    Expire,
    ClearHistory,
    /// Maintenance: `VACUUM` (Compact database).
    Compact,
    /// Maintenance: a copy of the database at this path (Back up...).
    Backup(PathBuf),
    Quit,
}

pub enum Event {
    /// A clip was recorded from clipboard sequence number `seq`.
    Added {
        meta: ClipMeta,
        seq: u32,
        /// The channel's order (newest first) when fixed clips kept their
        /// places; None when the new clip simply went first.
        order: Option<Vec<i64>>,
    },
    /// A channel's new order, newest first, after a clip was moved.
    Reordered {
        channel: u32,
        order: Vec<i64>,
    },
    /// A channel's clips, newest first, after clips were moved or copied in.
    Loaded {
        channel: u32,
        clips: Vec<ClipMeta>,
    },
    /// A copy for a protected channel, not recorded yet: ask, then `store`.
    Confirm {
        clip: Box<NewClip>,
        channel: u32,
        seq: u32,
    },
    /// One-time stop `token` skipped a copy.
    OnceUsed(u32),
    /// At sequence number `seq` the clipboard holds clip `clip` (an
    /// identical copy of the newest one), or is empty (`None`).
    Synced {
        seq: u32,
        clip: Option<i64>,
    },
    /// Clips deleted by a channel's limits or because their time was up.
    Removed(Vec<i64>),
    /// A held copy wasn't recorded after all: `never_record` or a card
    /// number.
    NotRecorded(NeverRecord),
    /// Hold clip: what was copied, not recorded.
    Held {
        clip: Box<NewClip>,
        seq: u32,
    },
    /// An edited clip was saved: its new metadata.
    Edited(ClipMeta),
    /// An edit couldn't be saved.
    EditFailed(String),
    /// A history entry was added.
    HistoryAdded,
    /// History entries were deleted by `keep_days` or Clear all, or edited.
    HistoryRemoved,
    /// Compact database finished, or why it didn't.
    Compacted(Result<(), String>),
    /// Back up finished: where, or why it didn't.
    BackedUp(PathBuf, Result<(), String>),
    Failed(String),
}

pub struct Worker {
    jobs: Sender<Job>,
    events: Receiver<Event>,
    done: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    /// Starts the thread, which takes over `store`. After each event it posts
    /// `notify_msg` to `notify`.
    pub fn start(store: Store, notify: HWND, notify_msg: u32) -> std::io::Result<Worker> {
        let (jobs_tx, jobs_rx) = mpsc::channel();
        let (events_tx, events_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        // HWND isn't Send; a window handle is valid on any thread.
        let notify = notify.0 as isize;
        let thread = std::thread::Builder::new().name("worker".into()).spawn(move || {
            run(store, jobs_rx, events_tx, notify, notify_msg);
            let _ = done_tx.send(());
        })?;
        Ok(Worker { jobs: jobs_tx, events: events_rx, done: done_rx, thread: Some(thread) })
    }

    /// Asks for the clipboard to be read and recorded.
    pub fn capture(&self, target: Target) {
        let _ = self.jobs.send(Job::Capture(target));
    }

    /// Asks whether the clipboard holds the newest clip of `channel`, without
    /// recording it.
    pub fn probe(&self, channel: u32) {
        let _ = self.jobs.send(Job::Probe(channel));
    }

    /// Records a clip that `Event::Confirm` asked about.
    pub fn store(&self, clip: Box<NewClip>, channel: u32, seq: u32, history: bool) {
        let _ = self.jobs.send(Job::Store { clip, channel, seq, history });
    }

    pub fn delete_history(&self, ids: Vec<i64>) {
        let _ = self.jobs.send(Job::DeleteHistory(ids));
    }

    pub fn edit_clip(&self, id: i64, path: PathBuf, image: bool) {
        let _ = self.jobs.send(Job::EditClip { id, path, image });
    }

    pub fn edit_history(&self, id: i64, path: PathBuf) {
        let _ = self.jobs.send(Job::EditHistory(id, path));
    }

    pub fn set_order(&self, channel: u32, ids: Vec<i64>) {
        let _ = self.jobs.send(Job::SetOrder(channel, ids));
    }

    pub fn swap_channels(&self, a: u32, b: u32) {
        let _ = self.jobs.send(Job::SwapChannels(a, b));
    }

    pub fn delete_channel(&self, id: u32) {
        let _ = self.jobs.send(Job::DeleteChannel(id));
    }

    pub fn tidy(&self) {
        let _ = self.jobs.send(Job::Tidy);
    }

    pub fn expire(&self) {
        let _ = self.jobs.send(Job::Expire);
    }

    pub fn set_limits(&self, channel: u32, limits: Limits) {
        let _ = self.jobs.send(Job::SetLimits(channel, limits));
    }

    pub fn clear_all(&self) {
        let _ = self.jobs.send(Job::ClearAll);
    }

    pub fn clear_history(&self) {
        let _ = self.jobs.send(Job::ClearHistory);
    }

    pub fn compact(&self) {
        let _ = self.jobs.send(Job::Compact);
    }

    pub fn backup(&self, to: PathBuf) {
        let _ = self.jobs.send(Job::Backup(to));
    }

    pub fn move_clip(&self, id: i64, to: u32) {
        let _ = self.jobs.send(Job::MoveClip(id, to));
    }

    pub fn copy_clip(&self, id: i64, to: u32) {
        let _ = self.jobs.send(Job::CopyClip(id, to));
    }

    pub fn clear(&self, channel: u32) {
        let _ = self.jobs.send(Job::Clear(channel));
    }

    pub fn clear_unfixed(&self, channel: u32) {
        let _ = self.jobs.send(Job::ClearUnfixed(channel));
    }

    pub fn add_channel(&self, id: u32, name: String) {
        let _ = self.jobs.send(Job::AddChannel(id, name));
    }

    pub fn rename_channel(&self, id: u32, name: String) {
        let _ = self.jobs.send(Job::RenameChannel(id, name));
    }

    pub fn configure(&self, config: Config) {
        let _ = self.jobs.send(Job::Configure(config));
    }

    pub fn delete(&self, id: i64) {
        let _ = self.jobs.send(Job::Delete(id));
    }

    pub fn set_fixed(&self, id: i64, fixed: bool) {
        let _ = self.jobs.send(Job::SetFixed(id, fixed));
    }

    pub fn set_tags(&self, id: i64, tags: String) {
        let _ = self.jobs.send(Job::SetTags(id, tags));
    }

    pub fn move_to_front(&self, channel: u32, id: i64) {
        let _ = self.jobs.send(Job::MoveToFront(channel, id));
    }

    pub fn try_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

impl Drop for Worker {
    /// Stops the thread, waiting at most two seconds: a read can hang on an app
    /// that doesn't render its clipboard data. The database is crash-safe, so
    /// exiting with the thread still running loses at most that one clip.
    fn drop(&mut self) {
        let _ = self.jobs.send(Job::Quit);
        match self.done.recv_timeout(Duration::from_secs(2)) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                if let Some(t) = self.thread.take() {
                    let _ = t.join();
                }
            }
            Err(RecvTimeoutError::Timeout) => dlog!("worker did not stop in time; leaving it"),
        }
    }
}

fn run(store: Store, jobs: Receiver<Job>, events: Sender<Event>, notify: isize, notify_msg: u32) {
    dlog!("worker started");
    let our_pid = std::process::id();
    let mut last_seq = 0;
    // The last one-time stop token that skipped a copy.
    let mut once_used = 0;
    let mut w = State {
        config: Config::default(),
        patterns: Vec::new(),
        limits: store.channel_limits().unwrap_or_else(|e| {
            dlog!("channel_limits: {e}");
            Vec::new()
        }),
    };
    dlog!("secure delete {}", if store.secure_delete() { "on" } else { "refused by this SQLite" });
    for job in jobs {
        let mut out = Vec::new();
        // Something was deleted: empty the log afterwards (secure delete).
        let mut deleted = false;
        match job {
            Job::Quit => break,
            Job::Configure(c) => {
                w.patterns = c
                    .never_record
                    .iter()
                    .filter_map(|p| regex_lite::Regex::new(p).inspect_err(|e| dlog!("never_record: {e}")).ok())
                    .collect();
                w.config = c;
                for ch in 0..w.limits.len().max(1) as u32 {
                    out.extend(trim(&store, ch, w.limits_of(ch)));
                }
                out.extend(expire(&store));
                out.extend(trim_history(&store, &w.config, false));
            }
            Job::SetLimits(ch, l) => {
                match store.set_channel_limits(ch, l) {
                    Ok(_) => dlog!("channel {ch}: at most {} clips, {} days", l.max_clips, l.max_age_days),
                    Err(e) => {
                        dlog!("set_channel_limits {ch}: {e}");
                        out.push(Event::Failed(e.to_string()));
                    }
                }
                w.reload_limits(&store);
                out.extend(trim(&store, ch, w.limits_of(ch)));
            }
            Job::Capture(target) => {
                let mut history = Vec::new();
                let event = capture(
                    &store,
                    &w,
                    our_pid,
                    &mut last_seq,
                    target.channel,
                    Some((target, &mut once_used)),
                    &mut history,
                );
                let trim_now = matches!(&event, Some(Event::Added { meta, .. }) if meta.channel == target.channel);
                out.extend(event);
                if trim_now {
                    out.extend(trim(&store, target.channel, w.limits_of(target.channel)));
                }
                out.extend(history);
            }
            Job::Probe(channel) => {
                out.extend(capture(&store, &w, our_pid, &mut last_seq, channel, None, &mut Vec::new()))
            }
            Job::Store { clip, channel, seq, history } => {
                let mut added = Vec::new();
                let event = store_clip(&store, &w, &clip, channel, seq, history, &mut added);
                let trim_now = matches!(&event, Some(Event::Added { .. }));
                out.extend(event);
                if trim_now {
                    out.extend(trim(&store, channel, w.limits_of(channel)));
                }
                out.extend(added);
            }
            Job::DeleteHistory(ids) => match store.delete_history(&ids) {
                Ok(n) => {
                    dlog!("history: {n} entries deleted");
                    deleted = n > 0;
                    out.push(Event::HistoryRemoved);
                }
                Err(e) => {
                    dlog!("delete_history: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            Job::EditClip { id, path, image } => {
                let read = if image {
                    read_image_file(&path)
                } else {
                    crate::edit::read_text_file(&path).map(|t| capture::text_clip(&t, 0))
                };
                match read.and_then(|c| store.edit_clip(id, &c).map_err(|e| e.to_string())) {
                    Ok(Some(meta)) => {
                        dlog!("clip {id} edited: {} {} B", meta.kind.label(), meta.size);
                        out.push(Event::Edited(meta));
                    }
                    Ok(None) => dlog!("clip {id} to edit is gone"),
                    Err(e) => {
                        dlog!("edit clip {id}: {e}");
                        out.push(Event::EditFailed(e));
                    }
                }
            }
            Job::EditHistory(id, path) => {
                let done = crate::edit::read_text_file(&path)
                    .and_then(|t| store.edit_history(id, &t).map_err(|e| e.to_string()));
                match done {
                    Ok(found) => {
                        dlog!("history entry {id} edited{}", if found { "" } else { " (was already gone)" });
                        out.push(Event::HistoryRemoved);
                    }
                    Err(e) => {
                        dlog!("edit history {id}: {e}");
                        out.push(Event::EditFailed(e));
                    }
                }
            }
            Job::SetOrder(channel, ids) => match store.set_order(channel, &ids) {
                Ok(true) => dlog!("channel {channel}: clips reordered"),
                Ok(false) => {
                    dlog!("channel {channel}: reorder skipped, its clips changed meanwhile");
                    out.push(reload(&store, channel));
                }
                Err(e) => {
                    dlog!("set_order {channel}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            Job::SwapChannels(a, b) => {
                match store.swap_channels(a, b) {
                    Ok(()) => dlog!("channels {a} and {b} swapped"),
                    Err(e) => {
                        dlog!("swap_channels {a} {b}: {e}");
                        out.push(Event::Failed(e.to_string()));
                    }
                }
                w.reload_limits(&store);
            }
            Job::DeleteChannel(id) => {
                match store.delete_channel(id) {
                    Ok(ids) => {
                        dlog!("channel {id} deleted with {} clips", ids.len());
                        deleted = !ids.is_empty();
                    }
                    Err(e) => {
                        dlog!("delete_channel {id}: {e}");
                        out.push(Event::Failed(e.to_string()));
                    }
                }
                w.reload_limits(&store);
            }
            Job::Tidy => {
                for ch in 0..w.limits.len().max(1) as u32 {
                    out.extend(trim(&store, ch, w.limits_of(ch)));
                }
                out.extend(expire(&store));
                out.extend(trim_history(&store, &w.config, false));
            }
            Job::Expire => out.extend(expire(&store)),
            Job::ClearHistory => out.extend(trim_history(&store, &w.config, true)),
            Job::Compact => {
                let r = store.compact().map_err(|e| e.to_string());
                dlog!("compact: {}", r.as_ref().err().map_or("done", String::as_str));
                out.push(Event::Compacted(r));
            }
            Job::Backup(to) => {
                // A file the user chose to replace: VACUUM INTO wants none.
                let r = match std::fs::remove_file(&to) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                    _ => store.backup_to(&to).map_err(|e| e.to_string()),
                };
                dlog!("backup: {}", r.as_ref().err().map_or("done", String::as_str));
                out.push(Event::BackedUp(to, r));
            }
            Job::ClearAll => match store.clear_all() {
                Ok(ids) => {
                    dlog!("all {} clips deleted", ids.len());
                    deleted = true;
                }
                Err(e) => {
                    dlog!("clear_all: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            Job::Delete(id) => match store.delete_clip(id) {
                Ok(found) => {
                    dlog!("clip {id} deleted{}", if found { "" } else { " (was already gone)" });
                    deleted = found;
                }
                Err(e) => {
                    dlog!("delete_clip {id}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            Job::SetFixed(id, fixed) => match store.set_fixed(id, fixed) {
                Ok(_) => dlog!("clip {id} {}", if fixed { "fixed" } else { "unfixed" }),
                Err(e) => {
                    dlog!("set_fixed {id}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            // The tags themselves are clip contents of a sort: not logged.
            Job::SetTags(id, tags) => match store.set_tags(id, &tags) {
                Ok(_) => dlog!("clip {id}: tags set"),
                Err(e) => {
                    dlog!("set_tags {id}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            Job::MoveToFront(channel, id) => match store.move_to_front(channel, id) {
                Ok(Some(order)) => {
                    dlog!("clip {id} moved to the front");
                    out.push(Event::Reordered { channel, order });
                }
                Ok(None) => dlog!("clip {id} to move is gone"),
                Err(e) => {
                    dlog!("move_to_front {id}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            Job::MoveClip(id, to) | Job::CopyClip(id, to) => {
                let copy = matches!(job, Job::CopyClip(..));
                let done = if copy { store.copy_clip(id, to).map(|n| n.is_some()) } else { store.move_clip(id, to) };
                match done.and_then(|found| Ok((found, store.list_channel(to)?))) {
                    Ok((found, clips)) => {
                        let what = if copy { "copied" } else { "moved" };
                        if found {
                            dlog!("clip {id} {what} to channel {to}");
                        } else {
                            dlog!("clip {id} to be {what} is gone");
                        }
                        out.push(Event::Loaded { channel: to, clips });
                    }
                    Err(e) => {
                        dlog!("move/copy clip {id} to channel {to}: {e}");
                        out.push(Event::Failed(e.to_string()));
                    }
                }
            }
            Job::Clear(channel) => match store.clear_channel(channel) {
                Ok(ids) => {
                    dlog!("channel {channel}: all {} clips deleted", ids.len());
                    deleted = !ids.is_empty();
                }
                Err(e) => {
                    dlog!("clear_channel {channel}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            Job::ClearUnfixed(channel) => match store.clear_unfixed(channel) {
                Ok(ids) => {
                    dlog!("channel {channel}: {} clips that weren't fixed deleted", ids.len());
                    deleted = !ids.is_empty();
                }
                Err(e) => {
                    dlog!("clear_unfixed {channel}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
            // Channel names are the user's words: not logged.
            Job::AddChannel(id, name) => {
                match store.add_channel(id, &name) {
                    Ok(()) => dlog!("channel {id} added"),
                    Err(e) => {
                        dlog!("add_channel {id}: {e}");
                        out.push(Event::Failed(e.to_string()));
                    }
                }
                w.reload_limits(&store);
            }
            Job::RenameChannel(id, name) => match store.rename_channel(id, &name) {
                Ok(_) => dlog!("channel {id} renamed"),
                Err(e) => {
                    dlog!("rename_channel {id}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
        }
        // Trims and expiries report what they deleted; so does Clear history.
        if deleted || out.iter().any(|e| matches!(e, Event::Removed(_) | Event::HistoryRemoved)) {
            checkpoint(&store);
        }
        if out.is_empty() {
            continue;
        }
        if out.into_iter().any(|e| events.send(e).is_err()) {
            break;
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(notify as *mut _)), notify_msg, WPARAM(0), LPARAM(0));
        }
    }
    dlog!("worker stopped");
}

/// The worker's settings and what it derives from them.
struct State {
    config: Config,
    /// `config.never_record`, compiled.
    patterns: Vec<regex_lite::Regex>,
    /// Every channel's limits as stored, by id (channel 0's are unused).
    limits: Vec<Limits>,
}

impl State {
    fn limits_of(&self, channel: u32) -> Limits {
        if channel == DEFAULT_CHANNEL {
            self.config.limits
        } else {
            self.limits.get(channel as usize).copied().unwrap_or_default()
        }
    }

    /// After channels were added, moved or deleted.
    fn reload_limits(&mut self, store: &Store) {
        match store.channel_limits() {
            Ok(l) => self.limits = l,
            Err(e) => dlog!("channel_limits: {e}"),
        }
    }

    /// When a copy made now in a sensitive program is deleted.
    fn expiry(&self, clip: &NewClip, now: i64) -> Option<i64> {
        clip.sensitive.then(|| now.saturating_add(self.config.sensitive_minutes as i64 * 60_000))
    }

    /// Why a copy isn't recorded at all, if it isn't.
    fn never_record(&self, clip: &NewClip) -> Option<NeverRecord> {
        let text = clip.text.as_deref().filter(|_| clip.kind == Kind::Text)?;
        capture::never_record(text, &self.patterns, self.config.skip_card_numbers)
    }
}

/// Empties the write-ahead log after a delete, so deleted clips don't stay
/// readable in it (secure delete, M12).
fn checkpoint(store: &Store) {
    match store.checkpoint() {
        Ok(true) => {}
        Ok(false) => dlog!("checkpoint: a reader is open; the next one finishes it"),
        Err(e) => dlog!("checkpoint: {e}"),
    }
}

/// Deletes the copies from sensitive programs whose time is up.
fn expire(store: &Store) -> Option<Event> {
    match store.delete_expired(now_utc_ms()) {
        Ok(ids) if ids.is_empty() => None,
        Ok(ids) => {
            dlog!("clips from sensitive programs deleted, their time was up: {}", ids.len());
            Some(Event::Removed(ids))
        }
        Err(e) => {
            dlog!("delete_expired: {e}");
            Some(Event::Failed(e.to_string()))
        }
    }
}

/// A channel's clips as stored, to put the app's list right.
fn reload(store: &Store, channel: u32) -> Event {
    match store.list_channel(channel) {
        Ok(clips) => Event::Loaded { channel, clips },
        Err(e) => Event::Failed(e.to_string()),
    }
}

/// An image file (an edited clip) as an image clip.
fn read_image_file(path: &std::path::Path) -> Result<NewClip, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let px = imaging::decode(&bytes)?;
    let hash = capture::image_hash(px.width, px.height, &px.data);
    let img = encode_image(&px, 0, Vec::new(), hash)?;
    Ok(capture::build_image(&Header::default(), img, 0))
}

/// Deletes history entries older than `keep_days` (all of them with 0, or
/// with `all`).
fn trim_history(store: &Store, config: &Config, all: bool) -> Option<Event> {
    let cutoff = if all { i64::MAX } else { crate::model::history_cutoff(now_utc_ms(), config.keep_days) };
    match store.trim_history(cutoff) {
        Ok(0) => None,
        Ok(n) => {
            dlog!("history: {n} entries deleted ({})", if all { "clear all" } else { "older than keep_days" });
            Some(Event::HistoryRemoved)
        }
        Err(e) => {
            dlog!("trim_history: {e}");
            Some(Event::Failed(e.to_string()))
        }
    }
}

/// Deletes the clips of `channel` beyond its limits: the oldest beyond
/// `max_clips`, and those older than `max_age_days`. Fixed clips stay.
fn trim(store: &Store, channel: u32, limits: Limits) -> Option<Event> {
    if limits.is_none() {
        return None;
    }
    let mut ids = Vec::new();
    if limits.max_clips > 0 {
        match store.trim_channel(channel, limits.max_clips) {
            Ok(gone) if !gone.is_empty() => {
                dlog!("channel {channel}: oldest clips deleted to keep at most {}: {}", limits.max_clips, gone.len());
                ids.extend(gone);
            }
            Ok(_) => {}
            Err(e) => {
                dlog!("trim_channel {channel}: {e}");
                return Some(Event::Failed(e.to_string()));
            }
        }
    }
    if let Some(cutoff) = model::age_cutoff(now_utc_ms(), limits.max_age_days) {
        match store.trim_age(channel, cutoff) {
            Ok(gone) if !gone.is_empty() => {
                dlog!("channel {channel}: clips older than {} days deleted: {}", limits.max_age_days, gone.len());
                ids.extend(gone);
            }
            Ok(_) => {}
            Err(e) => {
                dlog!("trim_age {channel}: {e}");
                return Some(Event::Failed(e.to_string()));
            }
        }
    }
    (!ids.is_empty()).then_some(Event::Removed(ids))
}

/// A clip read from the clipboard, before the dedupe check.
enum Pending {
    Ready(NewClip),
    /// Decoded but not yet encoded for storage: if it turns out to be a
    /// duplicate, the PNG encoding is skipped.
    Image {
        header: Header,
        px: Pixels,
        format: u32,
        data: Vec<u8>,
    },
}

/// Reads the clipboard and records a new clip in `channel` as `target` says,
/// with the last one-time stop token used. With no target it only learns
/// whether the clipboard holds the newest clip of `channel`, or nothing (the
/// startup probe).
fn capture(
    store: &Store,
    w: &State,
    our_pid: u32,
    last_seq: &mut u32,
    channel: u32,
    target: Option<(Target, &mut u32)>,
    added: &mut Vec<Event>,
) -> Option<Event> {
    let record = target.is_some();
    let own = target.as_ref().is_some_and(|(t, _)| t.own);
    let hold = target.as_ref().is_some_and(|(t, _)| t.hold);
    let history = target.as_ref().is_some_and(|(t, _)| t.history);
    let config = &w.config;
    // A copy from the History window: our own write, recorded all the same.
    let ctx = Ctx {
        own_seq: if own { 0 } else { clipboard::own_seq() },
        our_pid: if own { 0 } else { our_pid },
        last_seq: *last_seq,
        skip_private: config.skip_private,
        ignore_exes: &config.ignore_apps,
        ignore_classes: &config.ignore_classes,
        sensitive_exes: &config.sensitive_apps,
        sensitive_titles: &config.sensitive_titles,
        sensitive_browser_popups: config.sensitive_browser_popups,
    };
    let now = now_utc_ms();
    let (read, seq) = match clipboard::read(&ctx, now) {
        Ok(r) => r,
        Err(e) => {
            dlog!("capture: {e}");
            return None;
        }
    };
    if record {
        *last_seq = seq;
    }
    // Never recorded, and it doesn't use up a one-time stop. A held copy is
    // still shown: holding records nothing.
    if let Read::Clip(c) = &read
        && !hold
        && let Some(why) = w.never_record(c)
    {
        if record {
            dlog!("capture seq {seq}: skipped ({})", never_label(why));
        }
        return None;
    }
    let mut protected = false;
    if let Some((t, once_used)) = target.filter(|_| !hold) {
        protected = t.protected;
        // One-time stop skips the next real copy: not our own writes, not
        // the clipboard being emptied.
        let real = !matches!(read, Read::Skipped(Skip::Unchanged | Skip::OwnWrite | Skip::Empty));
        if t.once != 0 && t.once != *once_used && real {
            *once_used = t.once;
            dlog!("capture seq {seq}: skipped (one-time stop)");
            return Some(Event::OnceUsed(t.once));
        }
    }
    let pending = match read {
        Read::Clip(c) => Pending::Ready(c),
        Read::Image { header, format, data } => match clipboard::decode_image(format, &data) {
            Ok(px) => Pending::Image { header, px, format, data },
            Err(e) => {
                dlog!("capture seq {seq}: skipped ({:?}: {e})", Skip::Unreadable);
                return None;
            }
        },
        Read::Skipped(Skip::Empty) => return Some(Event::Synced { seq, clip: None }),
        Read::Skipped(skip) => {
            if skip != Skip::Unchanged {
                dlog!("capture seq {seq}: skipped ({skip:?})");
            }
            return None;
        }
    };
    let hash = match &pending {
        Pending::Ready(c) => c.hash,
        Pending::Image { px, .. } => capture::image_hash(px.width, px.height, &px.data),
    };
    if hold {
        let clip = match pending {
            Pending::Ready(c) => c,
            Pending::Image { header, px, format, data } => match encode_image(&px, format, data, hash) {
                Ok(img) => capture::build_image(&header, img, now),
                Err(e) => return Some(Event::Failed(e)),
            },
        };
        dlog!("capture seq {seq}: held, not recorded");
        return Some(Event::Held { clip: Box::new(clip), seq });
    }
    match store.newest(channel) {
        // With store_duplicates a copy is recorded again; a probe still learns
        // that the clipboard holds the newest clip.
        Ok(Some((id, h))) if h == hash && !(record && config.store_duplicates) => {
            if record {
                // The same text with other formatting: the newest clip takes
                // the new formatting, so it holds what was copied last.
                let updated = match &pending {
                    Pending::Ready(c) if c.kind == Kind::Text => {
                        store.update_formats(id, c).inspect_err(|e| dlog!("update_formats: {e}")).unwrap_or(false)
                    }
                    _ => false,
                };
                if updated {
                    dlog!("capture seq {seq}: same text as clip {id}; its formatting was updated");
                } else {
                    dlog!("capture seq {seq}: skipped ({:?})", Skip::Duplicate);
                }
            }
            return Some(Event::Synced { seq, clip: Some(id) });
        }
        Ok(_) => {}
        Err(e) => dlog!("newest: {e}"),
    }
    if !record {
        return None;
    }
    let clip = match pending {
        Pending::Ready(c) => c,
        Pending::Image { header, px, format, data } => match encode_image(&px, format, data, hash) {
            Ok(img) => capture::build_image(&header, img, now),
            Err(e) => {
                dlog!("capture seq {seq}: image not stored: {e}");
                return Some(Event::Failed(e));
            }
        },
    };
    if protected {
        dlog!("capture seq {seq}: channel {channel} is protected; asking first");
        return Some(Event::Confirm { clip: Box::new(clip), channel, seq });
    }
    add(store, w, &clip, channel, seq, history, added)
}

/// What the log says about a copy that is never recorded: the pattern's
/// number, never the text.
fn never_label(why: NeverRecord) -> String {
    match why {
        NeverRecord::Pattern(n) => format!("never_record #{n}"),
        NeverRecord::CardNumber => "card number".into(),
    }
}

/// Records a clip that was asked about, unless the channel's newest clip is
/// the same (and duplicates aren't stored).
fn store_clip(
    store: &Store,
    w: &State,
    clip: &NewClip,
    channel: u32,
    seq: u32,
    history: bool,
    added: &mut Vec<Event>,
) -> Option<Event> {
    // A held copy (a protected channel's question comes after the check).
    if let Some(why) = w.never_record(clip) {
        dlog!("capture seq {seq}: not recorded ({})", never_label(why));
        return Some(Event::NotRecorded(why));
    }
    match store.newest(channel) {
        Ok(Some((id, h))) if h == clip.hash && !w.config.store_duplicates => {
            dlog!("capture seq {seq}: skipped ({:?})", Skip::Duplicate);
            return Some(Event::Synced { seq, clip: Some(id) });
        }
        Ok(_) => {}
        Err(e) => dlog!("newest: {e}"),
    }
    add(store, w, clip, channel, seq, history, added)
}

/// Records `clip` in `channel`, and with `history` in the history too, which
/// adds `Event::HistoryAdded` (and maybe `HistoryRemoved`) to `added`. A copy
/// from a sensitive program gets its expiry and stays out of the history.
fn add(
    store: &Store,
    w: &State,
    clip: &NewClip,
    channel: u32,
    seq: u32,
    history: bool,
    added: &mut Vec<Event>,
) -> Option<Event> {
    let config = &w.config;
    let event = match store.add_clip(channel, clip, w.expiry(clip, now_utc_ms())) {
        Ok((meta, order)) => {
            // Metadata only: clip contents never go to the log.
            dlog!(
                "capture seq {seq}: clip {} {} {} B from {} in channel {channel}{}",
                meta.id,
                meta.kind.label(),
                meta.size,
                meta.source_exe.as_deref().unwrap_or("?"),
                if meta.expires_utc.is_some() { " (sensitive: expires, no history)" } else { "" }
            );
            Event::Added { meta, seq, order }
        }
        Err(e) => {
            dlog!("add_clip: {e}");
            return Some(Event::Failed(e.to_string()));
        }
    };
    if history
        && !clip.sensitive
        && config.keep_days > 0
        && let Some(h) = capture::history_entry(clip, config.store_images)
    {
        match store.add_history(&h) {
            Ok(id) => {
                dlog!("history entry {id}: {} {} B", h.kind.label(), h.size());
                added.push(Event::HistoryAdded);
                added.extend(trim_history(store, config, false));
            }
            Err(e) => {
                dlog!("add_history: {e}");
                added.push(Event::Failed(e.to_string()));
            }
        }
    }
    Some(event)
}

/// The PNG to store (the clipboard's own, if it offered one) and a thumbnail.
fn encode_image(px: &Pixels, format: u32, data: Vec<u8>, hash: Hash) -> Result<ImageClip, String> {
    let source_bytes = data.len() as u64;
    let png = if clipboard::is_png(format) { data } else { imaging::encode_png(px)? };
    let thumb = imaging::thumbnail(px).unwrap_or_else(|e| {
        // The preview then decodes the full image instead.
        dlog!("thumbnail: {e}");
        None
    });
    Ok(ImageClip { width: px.width, height: px.height, hash, png, thumb, source_bytes })
}

pub fn now_utc_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
