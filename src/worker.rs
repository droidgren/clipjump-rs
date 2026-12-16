//! The worker thread (PLAN.md §5.3): clipboard reads, image encoding and
//! database writes, off the UI thread.
//!
//! The UI thread sends jobs; the worker answers with events on a channel and
//! posts a message to the app window so the UI thread drains them.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::capture::{self, Ctx, Header, ImageClip, Skip};
use crate::clipboard::{self, Read};
use crate::dlog;
use crate::imaging::{self, Pixels};
use crate::model::{ClipMeta, DEFAULT_CHANNEL, Hash, Kind, NewClip};
use crate::store::Store;

/// The settings the worker uses (the `[capture]` section).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    /// Most clips kept in channel 0; 0 = no limit.
    pub max_clips: u32,
    pub store_duplicates: bool,
    pub ignore_apps: Vec<String>,
}

enum Job {
    /// New settings; also trims the channel to the new limit.
    Configure(Config),
    /// Read the clipboard and record it.
    Capture,
    /// Read the clipboard only to learn whether it holds the newest clip.
    Probe,
    Delete(i64),
    SetFixed(i64, bool),
    SetTags(i64, String),
    /// Q in paste mode.
    MoveToFront(i64),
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
    /// The channel's new order, newest first, after a clip was moved.
    Reordered(Vec<i64>),
    /// At sequence number `seq` the clipboard holds clip `clip` (an
    /// identical copy of the newest one), or is empty (`None`).
    Synced {
        seq: u32,
        clip: Option<i64>,
    },
    /// Clips deleted to stay within `max_clips`.
    Removed(Vec<i64>),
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
    pub fn capture(&self) {
        let _ = self.jobs.send(Job::Capture);
    }

    /// Asks whether the clipboard holds the newest clip, without recording it.
    pub fn probe(&self) {
        let _ = self.jobs.send(Job::Probe);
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

    pub fn move_to_front(&self, id: i64) {
        let _ = self.jobs.send(Job::MoveToFront(id));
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
    let mut config = Config::default();
    for job in jobs {
        let mut out = Vec::new();
        match job {
            Job::Quit => break,
            Job::Configure(c) => {
                config = c;
                out.extend(trim(&store, config.max_clips));
            }
            Job::Capture => {
                let event = capture(&store, &config, our_pid, &mut last_seq, true);
                let added = matches!(event, Some(Event::Added { .. }));
                out.extend(event);
                if added {
                    out.extend(trim(&store, config.max_clips));
                }
            }
            Job::Probe => out.extend(capture(&store, &config, our_pid, &mut last_seq, false)),
            Job::Delete(id) => match store.delete_clip(id) {
                Ok(found) => dlog!("clip {id} deleted{}", if found { "" } else { " (was already gone)" }),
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
            Job::MoveToFront(id) => match store.move_to_front(DEFAULT_CHANNEL, id) {
                Ok(Some(order)) => {
                    dlog!("clip {id} moved to the front");
                    out.push(Event::Reordered(order));
                }
                Ok(None) => dlog!("clip {id} to move is gone"),
                Err(e) => {
                    dlog!("move_to_front {id}: {e}");
                    out.push(Event::Failed(e.to_string()));
                }
            },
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

/// Deletes the oldest clips beyond `max_clips` (0 = no limit).
fn trim(store: &Store, max_clips: u32) -> Option<Event> {
    if max_clips == 0 {
        return None;
    }
    match store.trim_channel(DEFAULT_CHANNEL, max_clips) {
        Ok(ids) if ids.is_empty() => None,
        Ok(ids) => {
            dlog!("{} oldest clips deleted to keep at most {max_clips}", ids.len());
            Some(Event::Removed(ids))
        }
        Err(e) => {
            dlog!("trim_channel: {e}");
            Some(Event::Failed(e.to_string()))
        }
    }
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

/// Reads the clipboard; with `record`, stores a new clip.
fn capture(store: &Store, config: &Config, our_pid: u32, last_seq: &mut u32, record: bool) -> Option<Event> {
    let ctx = Ctx { own_seq: clipboard::own_seq(), our_pid, last_seq: *last_seq, ignore_exes: &config.ignore_apps };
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
    match store.newest(DEFAULT_CHANNEL) {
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
    match store.add_clip(DEFAULT_CHANNEL, &clip) {
        Ok((meta, order)) => {
            // Metadata only: clip contents never go to the log.
            dlog!(
                "capture seq {seq}: clip {} {} {} B from {}",
                meta.id,
                meta.kind.label(),
                meta.size,
                meta.source_exe.as_deref().unwrap_or("?")
            );
            Some(Event::Added { meta, seq, order })
        }
        Err(e) => {
            dlog!("add_clip: {e}");
            Some(Event::Failed(e.to_string()))
        }
    }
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
