//! Paste mode (PLAN.md §1.2, §5.5): a pure state machine, no Win32.
//!
//! The keyboard hook turns key presses into calls here; the app renders the
//! returned `View` and carries out the `Outcome` when Ctrl is released.
//!
//! **Entries.** The clips of the channel, newest first. When the clipboard
//! holds something that isn't a recorded clip (a password from a password
//! manager, a copy that hasn't been read yet, what was there at startup), an extra
//! entry, `Live`, comes first. Releasing Ctrl on it sends a plain Ctrl+V, so a
//! quick Ctrl+V tap always pastes what is really on the clipboard. The original
//! records every copy, so it never needs this.

/// A key pressed while paste mode is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// V: one older, wrapping from the oldest to the newest.
    Next,
    /// C: one newer, wrapping.
    Prev,
    /// X: cycle the action Paste → Cancel → Delete → Cancel.
    Cycle,
    /// A: jump to the newest clip.
    Newest,
    /// 1..9: jump that many entries, older (or newer after `-`).
    Digit(u8),
    /// `-`: flip the direction of the number keys.
    ToggleDirection,
}

pub const VK_V: u32 = 0x56;
const VK_SUBTRACT: u32 = 0x6D;
const VK_OEM_MINUS: u32 = 0xBD;
const VK_NUMPAD1: u32 = 0x61;
const VK_NUMPAD9: u32 = 0x69;

/// The paste-mode key for a virtual-key code, if any. `trigger` is the key
/// that opens paste mode (V); pressing it again moves to the next clip.
/// Called from the keyboard hook, so it must stay cheap.
pub fn key_for_vk(vk: u32, trigger: u32) -> Option<Key> {
    match vk {
        _ if vk == trigger => Some(Key::Next),
        0x43 => Some(Key::Prev),   // C
        0x58 => Some(Key::Cycle),  // X
        0x41 => Some(Key::Newest), // A
        0x31..=0x39 => Some(Key::Digit((vk - 0x30) as u8)),
        VK_NUMPAD1..=VK_NUMPAD9 => Some(Key::Digit((vk - VK_NUMPAD1 + 1) as u8)),
        VK_OEM_MINUS | VK_SUBTRACT => Some(Key::ToggleDirection),
        _ => None,
    }
}

/// What releasing Ctrl will do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Paste,
    Cancel,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// The clipboard as it is, not a recorded clip.
    Live,
    /// A clip by index, 0 = newest.
    Clip(usize),
}

/// What the preview shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    /// None when there is nothing at all to paste.
    pub entry: Option<Entry>,
    /// Number of clips in the channel.
    pub clips: usize,
    pub action: Action,
    /// The number keys jump to newer clips.
    pub backwards: bool,
    /// X can switch to Delete here.
    pub can_delete: bool,
}

/// What to do once Ctrl is released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to paste (empty channel, empty clipboard).
    Nothing,
    /// Send Ctrl+V without touching the clipboard.
    PasteLive,
    /// Put clip `index` on the clipboard and paste it; with `pop`, delete it afterwards.
    Paste {
        index: usize,
        pop: bool,
    },
    Delete {
        index: usize,
    },
    Cancelled,
}

#[derive(Debug, Clone, Copy)]
struct Session {
    clips: usize,
    live: bool,
    /// Entry index: with `live`, 0 is Live and clip i is entry i + 1.
    pos: usize,
    action: Action,
    backwards: bool,
}

impl Session {
    fn count(&self) -> usize {
        self.clips + self.live as usize
    }

    fn entry(&self) -> Option<Entry> {
        if self.count() == 0 {
            None
        } else if self.live && self.pos == 0 {
            Some(Entry::Live)
        } else {
            Some(Entry::Clip(self.pos - self.live as usize))
        }
    }

    fn step(&mut self, delta: isize) {
        let n = self.count() as isize;
        if n > 0 {
            self.pos = (self.pos as isize + delta).rem_euclid(n) as usize;
        }
    }

    fn view(&self) -> View {
        let entry = self.entry();
        View {
            entry,
            clips: self.clips,
            action: self.action,
            backwards: self.backwards,
            can_delete: matches!(entry, Some(Entry::Clip(_))),
        }
    }
}

#[derive(Debug)]
pub struct PasteMode {
    /// PreserveClipPos: the next paste mode starts at the last pasted clip.
    preserve: bool,
    /// Where the next paste mode starts (clip index), if `preserve`.
    saved: usize,
    session: Option<Session>,
}

impl PasteMode {
    pub fn new(preserve: bool) -> PasteMode {
        PasteMode { preserve, saved: 0, session: None }
    }

    /// Changes PreserveClipPos (settings reloaded). Turning it off forgets the
    /// saved position.
    pub fn set_preserve(&mut self, preserve: bool) {
        self.preserve = preserve;
        if !preserve {
            self.saved = 0;
        }
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    /// Opens paste mode over `clips` clips. `live`: the clipboard holds
    /// something that isn't a recorded clip; it comes first and is selected.
    pub fn start(&mut self, clips: usize, live: bool) -> View {
        let pos = if live || clips == 0 {
            0
        } else if self.preserve {
            self.saved.min(clips - 1)
        } else {
            0
        };
        let s = Session { clips, live, pos, action: Action::Paste, backwards: false };
        self.session = Some(s);
        s.view()
    }

    /// Handles a key; returns the new view, or None if paste mode isn't open.
    pub fn key(&mut self, key: Key) -> Option<View> {
        let s = self.session.as_mut()?;
        match (s.action, key) {
            (_, Key::Cycle) => {
                s.action = match s.action {
                    Action::Paste | Action::Delete => Action::Cancel,
                    Action::Cancel if matches!(s.entry(), Some(Entry::Clip(_))) => Action::Delete,
                    Action::Cancel => Action::Cancel,
                };
            }
            // As in the original, once X is pressed only X does anything.
            (Action::Cancel | Action::Delete, _) => {}
            (Action::Paste, Key::Next) => s.step(1),
            (Action::Paste, Key::Prev) => s.step(-1),
            (Action::Paste, Key::Newest) => {
                if s.clips > 0 {
                    s.pos = s.live as usize;
                }
            }
            (Action::Paste, Key::Digit(d)) => {
                let d = d as isize;
                s.step(if s.backwards { -d } else { d });
            }
            (Action::Paste, Key::ToggleDirection) => s.backwards = !s.backwards,
        }
        Some(s.view())
    }

    /// Ctrl was released: closes paste mode and says what to do. `shift`: Shift
    /// was held, which makes a paste a pop (paste, then delete).
    pub fn release(&mut self, shift: bool) -> Outcome {
        let Some(s) = self.session.take() else { return Outcome::Nothing };
        let outcome = match (s.action, s.entry()) {
            (Action::Cancel, _) => Outcome::Cancelled,
            (_, None) => Outcome::Nothing,
            (Action::Paste, Some(Entry::Live)) => Outcome::PasteLive,
            (Action::Paste, Some(Entry::Clip(index))) => Outcome::Paste { index, pop: shift },
            (Action::Delete, Some(Entry::Clip(index))) => Outcome::Delete { index },
            // Cycle never selects Delete on Live.
            (Action::Delete, Some(Entry::Live)) => Outcome::Cancelled,
        };
        if self.preserve {
            match outcome {
                // After a pop the next older clip slides into this index.
                Outcome::Paste { index, .. } => self.saved = index,
                Outcome::PasteLive => self.saved = 0,
                Outcome::Delete { index } if index < self.saved => self.saved -= 1,
                _ => {}
            }
        }
        outcome
    }

    /// Closes paste mode without doing anything (Ctrl release missed, session
    /// locked). Returns whether it was open.
    pub fn abort(&mut self) -> bool {
        self.session.take().is_some()
    }

    /// A new clip was recorded: the next paste mode starts at the newest clip.
    pub fn clip_added(&mut self) {
        self.saved = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Key::*;

    /// Runs a session: `start(clips, live)`, the keys, then release.
    fn run(pm: &mut PasteMode, clips: usize, live: bool, keys: &[Key], shift: bool) -> Outcome {
        pm.start(clips, live);
        for &k in keys {
            pm.key(k).unwrap();
        }
        pm.release(shift)
    }

    fn fresh() -> PasteMode {
        PasteMode::new(true)
    }

    #[test]
    fn tap_pastes_the_newest() {
        assert_eq!(run(&mut fresh(), 5, false, &[], false), Outcome::Paste { index: 0, pop: false });
    }

    #[test]
    fn trigger_v_v_pastes_the_third_newest() {
        assert_eq!(run(&mut fresh(), 5, false, &[Next, Next], false), Outcome::Paste { index: 2, pop: false });
    }

    #[test]
    fn wraps_at_both_ends() {
        assert_eq!(run(&mut fresh(), 3, false, &[Next, Next, Next], false), Outcome::Paste { index: 0, pop: false });
        assert_eq!(run(&mut fresh(), 3, false, &[Prev], false), Outcome::Paste { index: 2, pop: false });
        assert_eq!(run(&mut fresh(), 1, false, &[Next, Prev, Next], false), Outcome::Paste { index: 0, pop: false });
    }

    #[test]
    fn x_cancels_and_x_x_deletes() {
        let mut pm = fresh();
        assert_eq!(run(&mut pm, 3, false, &[Next, Cycle], false), Outcome::Cancelled);
        assert_eq!(run(&mut pm, 3, false, &[Next, Cycle, Cycle], false), Outcome::Delete { index: 1 });
        assert_eq!(run(&mut pm, 3, false, &[Cycle, Cycle, Cycle], false), Outcome::Cancelled);
        // Shift doesn't turn a cancel or delete into anything else.
        assert_eq!(run(&mut pm, 3, false, &[Cycle], true), Outcome::Cancelled);
    }

    #[test]
    fn after_x_only_x_works() {
        let mut pm = fresh();
        pm.start(5, false);
        pm.key(Cycle);
        for k in [Next, Next, Prev, Newest, Digit(3), ToggleDirection] {
            pm.key(k);
        }
        let v = pm.key(Cycle).unwrap();
        assert_eq!((v.entry, v.action, v.backwards), (Some(Entry::Clip(0)), Action::Delete, false));
        assert_eq!(pm.release(false), Outcome::Delete { index: 0 });
    }

    #[test]
    fn shift_pops() {
        assert_eq!(run(&mut fresh(), 4, false, &[Next], true), Outcome::Paste { index: 1, pop: true });
    }

    #[test]
    fn newest_and_digits() {
        let mut pm = PasteMode::new(false);
        assert_eq!(run(&mut pm, 20, false, &[Digit(5)], false), Outcome::Paste { index: 5, pop: false });
        assert_eq!(run(&mut pm, 20, false, &[Digit(5), Digit(9)], false), Outcome::Paste { index: 14, pop: false });
        assert_eq!(run(&mut pm, 20, false, &[Next, Next, Newest], false), Outcome::Paste { index: 0, pop: false });
        // `-` flips the direction; jumps wrap.
        assert_eq!(
            run(&mut pm, 20, false, &[ToggleDirection, Digit(3)], false),
            Outcome::Paste { index: 17, pop: false }
        );
        assert_eq!(
            run(&mut pm, 20, false, &[ToggleDirection, ToggleDirection, Digit(3)], false),
            Outcome::Paste { index: 3, pop: false }
        );
        assert_eq!(run(&mut pm, 4, false, &[Digit(9)], false), Outcome::Paste { index: 1, pop: false });
        // The direction doesn't carry over to the next session.
        let v = pm.start(20, false);
        assert!(!v.backwards);
    }

    #[test]
    fn empty_channel() {
        let mut pm = fresh();
        let v = pm.start(0, false);
        assert_eq!(v.entry, None);
        assert!(!v.can_delete);
        for k in [Next, Prev, Newest, Digit(4)] {
            assert_eq!(pm.key(k).unwrap().entry, None);
        }
        assert_eq!(pm.release(false), Outcome::Nothing);
        assert_eq!(run(&mut pm, 0, false, &[Cycle, Cycle], false), Outcome::Cancelled);
    }

    #[test]
    fn live_entry_comes_first() {
        let mut pm = fresh();
        let v = pm.start(3, true);
        assert_eq!((v.entry, v.can_delete), (Some(Entry::Live), false));
        assert_eq!(pm.release(true), Outcome::PasteLive);
        // V moves to the newest clip; wrapping comes back to Live.
        assert_eq!(run(&mut pm, 3, true, &[Next], false), Outcome::Paste { index: 0, pop: false });
        assert_eq!(run(&mut pm, 3, true, &[Next, Next, Next, Next], false), Outcome::PasteLive);
        assert_eq!(run(&mut pm, 3, true, &[Prev], false), Outcome::Paste { index: 2, pop: false });
        assert_eq!(run(&mut pm, 3, true, &[Newest], false), Outcome::Paste { index: 0, pop: false });
        // Live can't be deleted: X keeps Cancel.
        assert_eq!(run(&mut pm, 3, true, &[Cycle, Cycle], false), Outcome::Cancelled);
        // An empty channel with something unrecorded on the clipboard.
        assert_eq!(run(&mut pm, 0, true, &[Next, Newest], false), Outcome::PasteLive);
    }

    #[test]
    fn preserve_position_on() {
        let mut pm = fresh();
        assert_eq!(run(&mut pm, 5, false, &[Next, Next], false), Outcome::Paste { index: 2, pop: false });
        // The next session starts on the pasted clip.
        assert_eq!(pm.start(5, false).entry, Some(Entry::Clip(2)));
        assert_eq!(pm.release(false), Outcome::Paste { index: 2, pop: false });
        // Cancel keeps it.
        assert_eq!(run(&mut pm, 5, false, &[Next, Cycle], false), Outcome::Cancelled);
        assert_eq!(pm.start(5, false).entry, Some(Entry::Clip(2)));
        pm.abort();
        // Deleting a newer clip shifts it down by one.
        assert_eq!(run(&mut pm, 5, false, &[Prev, Prev, Cycle, Cycle], false), Outcome::Delete { index: 0 });
        assert_eq!(pm.start(4, false).entry, Some(Entry::Clip(1)));
        pm.abort();
        // A new capture resets it.
        pm.clip_added();
        assert_eq!(pm.start(5, false).entry, Some(Entry::Clip(0)));
        pm.abort();
    }

    #[test]
    fn preserve_position_is_clamped_and_skipped_for_live() {
        let mut pm = fresh();
        assert_eq!(run(&mut pm, 5, false, &[Prev], true), Outcome::Paste { index: 4, pop: true });
        // The popped clip is gone: start at the new oldest.
        assert_eq!(pm.start(4, false).entry, Some(Entry::Clip(3)));
        pm.abort();
        // Something unrecorded on the clipboard always starts on Live.
        assert_eq!(pm.start(4, true).entry, Some(Entry::Live));
        assert_eq!(pm.release(false), Outcome::PasteLive);
        assert_eq!(pm.start(4, false).entry, Some(Entry::Clip(0)));
        pm.abort();
    }

    #[test]
    fn preserve_position_off() {
        let mut pm = PasteMode::new(false);
        assert_eq!(run(&mut pm, 5, false, &[Next, Next], false), Outcome::Paste { index: 2, pop: false });
        assert_eq!(pm.start(5, false).entry, Some(Entry::Clip(0)));
    }

    #[test]
    fn keys_and_release_without_session() {
        let mut pm = fresh();
        assert_eq!(pm.key(Next), None);
        assert_eq!(pm.release(false), Outcome::Nothing);
        assert!(!pm.abort());
        pm.start(1, false);
        assert!(pm.is_active());
        assert!(pm.abort());
        assert!(!pm.is_active());
    }

    #[test]
    fn vk_mapping() {
        assert_eq!(key_for_vk(VK_V, VK_V), Some(Next));
        assert_eq!(key_for_vk(b'C' as u32, VK_V), Some(Prev));
        assert_eq!(key_for_vk(b'X' as u32, VK_V), Some(Cycle));
        assert_eq!(key_for_vk(b'A' as u32, VK_V), Some(Newest));
        assert_eq!(key_for_vk(b'1' as u32, VK_V), Some(Digit(1)));
        assert_eq!(key_for_vk(b'9' as u32, VK_V), Some(Digit(9)));
        assert_eq!(key_for_vk(b'0' as u32, VK_V), None);
        assert_eq!(key_for_vk(0x61, VK_V), Some(Digit(1)));
        assert_eq!(key_for_vk(0x69, VK_V), Some(Digit(9)));
        assert_eq!(key_for_vk(0x60, VK_V), None); // numpad 0
        assert_eq!(key_for_vk(0xBD, VK_V), Some(ToggleDirection));
        assert_eq!(key_for_vk(0x6D, VK_V), Some(ToggleDirection));
        assert_eq!(key_for_vk(b'S' as u32, VK_V), None);
        assert_eq!(key_for_vk(0xA2, VK_V), None); // Ctrl itself
        // Another trigger key: V is then just a letter.
        assert_eq!(key_for_vk(b'B' as u32, b'B' as u32), Some(Next));
        assert_eq!(key_for_vk(VK_V, b'B' as u32), None);
    }
}
