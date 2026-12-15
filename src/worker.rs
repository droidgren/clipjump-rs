//! The worker thread (PLAN.md §5.3): clipboard reads and database writes, off
//! the UI thread.
//!
//! The UI thread sends jobs; the worker answers with events on a channel and
//! posts a message to the app window so the UI thread drains them.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::capture::{Ctx, DEFAULT_IGNORE_EXES, Skip};
use crate::clipboard::{self, Read};
use crate::dlog;
use crate::model::{ClipMeta, DEFAULT_CHANNEL};
use crate::store::Store;

enum Job {
    Capture,
    Quit,
}

pub enum Event {
    Added(ClipMeta),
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
    for job in jobs {
        let event = match job {
            Job::Quit => break,
            Job::Capture => capture(&store, our_pid, &mut last_seq),
        };
        if let Some(e) = event {
            if events.send(e).is_err() {
                break;
            }
            unsafe {
                let _ = PostMessageW(Some(HWND(notify as *mut _)), notify_msg, WPARAM(0), LPARAM(0));
            }
        }
    }
    dlog!("worker stopped");
}

fn capture(store: &Store, our_pid: u32, last_seq: &mut u32) -> Option<Event> {
    let ctx = Ctx { own_seq: clipboard::own_seq(), our_pid, last_seq: *last_seq, ignore_exes: DEFAULT_IGNORE_EXES };
    let (read, seq) = match clipboard::read(&ctx, now_utc_ms()) {
        Ok(r) => r,
        Err(e) => {
            dlog!("capture: {e}");
            return None;
        }
    };
    *last_seq = seq;
    let clip = match read {
        Read::Clip(c) => c,
        Read::Skipped(skip) => {
            if skip != Skip::Unchanged {
                dlog!("capture seq {seq}: skipped ({skip:?})");
            }
            return None;
        }
    };
    match store.newest_hash(DEFAULT_CHANNEL) {
        Ok(Some(h)) if h == clip.hash => {
            dlog!("capture seq {seq}: skipped ({:?})", Skip::Duplicate);
            return None;
        }
        Ok(_) => {}
        Err(e) => dlog!("newest_hash: {e}"),
    }
    match store.add_clip(DEFAULT_CHANNEL, &clip) {
        Ok(meta) => {
            // Metadata only: clip contents never go to the log.
            dlog!(
                "capture seq {seq}: clip {} {} {} B from {}",
                meta.id,
                meta.kind.label(),
                meta.size,
                meta.source_exe.as_deref().unwrap_or("?")
            );
            Some(Event::Added(meta))
        }
        Err(e) => {
            dlog!("add_clip: {e}");
            Some(Event::Failed(e.to_string()))
        }
    }
}

pub fn now_utc_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
