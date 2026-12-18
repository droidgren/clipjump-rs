//! Paste mode (PLAN.md §1.2, §5.5): a pure state machine, no Win32.
//!
//! The keyboard hook turns key presses into calls here; the app renders the
//! returned `View`, carries out each key's `Effect` at once, and the `Outcome`
//! when Ctrl is released.
//!
//! **Entries.** The clips of the channel, newest first. When the clipboard
//! holds something that isn't a recorded clip (a password from a password
//! manager, a copy that hasn't been read yet, what was there at startup), an extra
//! entry, `Live`, comes first. Releasing Ctrl on it sends a plain Ctrl+V, so a
//! quick Ctrl+V tap always pastes what is really on the clipboard. The original
//! records every copy, so it never needs this.
//!
//! **Paste format.** The format chosen with Z lasts across paste modes, as in
//! the original, unless `revert` sets it back to the default after each paste
//! mode.
//!
//! **Channels.** Paste mode shows one channel; Up and Down ask the app to
//! switch (`Effect::Channel`), and the app calls `switch`. Each channel
//! remembers where paste mode was in it, as in the original.
//!
//! **Joining** (J, an addition): each J adds the next older clip to the one
//! shown, and releasing Ctrl pastes them as one text, oldest first, which the
//! app also saves as a new clip. The app checks that they are text clips
//! (`Effect::Join`) and calls `join`. Any key that moves, X, Up and Down end
//! the join.

use std::collections::BTreeMap;

use crate::formats::Format;

/// A key pressed while paste mode is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// V: one older, wrapping from the oldest to the newest.
    Next,
    /// C: one newer, wrapping.
    Prev,
    /// X: cycle the action Paste → Cancel → Delete → Move → Copy → Delete
    /// all → Cancel.
    Cycle,
    /// A: jump to the newest clip.
    Newest,
    /// 1..9: jump that many entries, older (or newer after `-`).
    Digit(u8),
    /// `-`: flip the direction of the number keys.
    ToggleDirection,
    /// Z: the next paste format.
    NextFormat,
    /// Space: fix or unfix the clip at its position.
    Fix,
    /// Q: move the clip to the front.
    MoveFirst,
    /// S: put the clip on the clipboard and close.
    ToSystem,
    /// E: export the clip to a file and close.
    Export,
    /// T: close and ask for the clip's tags.
    Tag,
    /// H: close and open the clip in an editor.
    Edit,
    /// Enter: paste now and stay open (multi-paste).
    MultiPaste,
    /// F1: show or hide the list of keys.
    Help,
    /// Up / Down: the next / previous channel.
    ChannelUp,
    ChannelDown,
    /// F: search the clips of every channel (search-paste mode).
    Search,
    /// J: join the next older clip to the one shown (or to the join).
    Join,
}

pub const VK_V: u32 = 0x56;
const VK_RETURN: u32 = 0x0D;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_SPACE: u32 = 0x20;
const VK_F1: u32 = 0x70;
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
        0x5A => Some(Key::NextFormat), // Z
        VK_SPACE => Some(Key::Fix),    // Space
        0x51 => Some(Key::MoveFirst),  // Q
        0x53 => Some(Key::ToSystem),   // S
        0x45 => Some(Key::Export),     // E
        0x54 => Some(Key::Tag),        // T
        0x48 => Some(Key::Edit),       // H
        0x46 => Some(Key::Search),     // F
        0x4A => Some(Key::Join),       // J
        VK_RETURN => Some(Key::MultiPaste),
        VK_F1 => Some(Key::Help),
        VK_UP => Some(Key::ChannelUp),
        VK_DOWN => Some(Key::ChannelDown),
        _ => None,
    }
}

/// What releasing Ctrl will do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Paste,
    Cancel,
    Delete,
    /// Move or copy the clip to a channel chosen in a window.
    Move,
    Copy,
    /// Delete every clip in the channel, after asking.
    DeleteAll,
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
    /// The channel shown, and its number of clips.
    pub channel: u32,
    pub clips: usize,
    pub action: Action,
    /// The number keys jump to newer clips.
    pub backwards: bool,
    /// A clip is shown, so X goes on from Cancel to Delete and the rest.
    pub on_clip: bool,
    /// The paste format; None = as copied.
    pub format: Option<Format>,
    /// F1: show the keys instead of the clip.
    pub help: bool,
    /// Enter has pasted in this paste mode: releasing Ctrl just closes it.
    pub multi: bool,
    /// J: the clip shown is joined with the older ones down to this index.
    pub join: Option<usize>,
}

/// What to do once Ctrl is released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to paste (empty channel, empty clipboard).
    Nothing,
    /// Send Ctrl+V without touching the clipboard.
    PasteLive,
    /// Put clip `index` on the clipboard in `format` and paste it; with
    /// `pop`, delete it afterwards.
    Paste {
        index: usize,
        pop: bool,
        format: Option<Format>,
    },
    Delete {
        index: usize,
    },
    /// Ask for a channel, then move or copy clip `index` there.
    Move {
        index: usize,
    },
    Copy {
        index: usize,
    },
    /// Paste clips `from` (the newer) to `to` joined, oldest first, in
    /// `format`, and save the text as a new clip.
    PasteJoined {
        from: usize,
        to: usize,
        format: Option<Format>,
    },
    /// Ask, then delete every clip in the channel.
    DeleteAll,
    Cancelled,
    /// Closed after a multi-paste: nothing more to do.
    Closed,
}

/// What a key does besides changing the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    /// Space: fix or unfix clip `index`.
    ToggleFixed(usize),
    /// Q: move clip `index` to the front; the app reorders the clips (fixed
    /// ones keep their places) and calls `select` with its new index.
    MoveToFirst(usize),
    /// Enter: paste now (`Outcome::Paste` or `PasteLive`); paste mode stays open.
    Paste(Outcome),
    /// S, E, T, H: paste mode has closed; act on clip `index`.
    ToSystem(usize),
    Export(usize),
    Tag(usize),
    Edit(usize),
    /// Up (+1) or Down (-1): the app picks the channel and calls `switch`.
    Channel(i32),
    /// F: the app opens the search box. Paste mode stays open meanwhile; the
    /// app ends it with `abort`, or goes back to it with `switch` and `select`.
    Search,
    /// J: the app checks that clips `from` to `to` are all text, and calls
    /// `join(to)` if they are. `to` is past the oldest clip when there is no
    /// older one.
    Join {
        from: usize,
        to: usize,
    },
}

/// The result of a key: the new view (None once paste mode has closed) and
/// what to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub view: Option<View>,
    pub effect: Effect,
}

#[derive(Debug, Clone, Copy)]
struct Session {
    channel: u32,
    clips: usize,
    live: bool,
    /// Entry index: with `live`, 0 is Live and clip i is entry i + 1.
    pos: usize,
    action: Action,
    backwards: bool,
    help: bool,
    multi: bool,
    /// J: joined down to this clip index.
    join: Option<usize>,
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

    fn clip(&self) -> Option<usize> {
        match self.entry() {
            Some(Entry::Clip(i)) => Some(i),
            _ => None,
        }
    }

    fn step(&mut self, delta: isize) {
        let n = self.count() as isize;
        if n > 0 {
            self.pos = (self.pos as isize + delta).rem_euclid(n) as usize;
        }
    }
}

#[derive(Debug)]
pub struct PasteMode {
    /// PreserveClipPos: the next paste mode starts at the last pasted clip.
    preserve: bool,
    /// Per channel, the clip index paste mode was last at there: where it
    /// starts next time if `preserve`, and where a switch to that channel
    /// lands. Missing = the newest clip.
    saved: BTreeMap<u32, usize>,
    /// The paste format now, the one to go back to, and those Z steps through.
    format: Option<Format>,
    default_format: Option<Format>,
    cycle: Vec<Format>,
    /// Back to the default format after each paste mode.
    revert: bool,
    session: Option<Session>,
    /// The next paste mode in this channel starts at this clip, once (the
    /// Organizer's Open in paste mode), even without `preserve`.
    start_next: Option<(u32, usize)>,
}

impl PasteMode {
    pub fn new(preserve: bool) -> PasteMode {
        PasteMode {
            preserve,
            saved: BTreeMap::new(),
            format: None,
            default_format: None,
            cycle: Vec::new(),
            revert: false,
            session: None,
            start_next: None,
        }
    }

    /// Changes PreserveClipPos (settings reloaded). Turning it off forgets the
    /// saved position.
    pub fn set_preserve(&mut self, preserve: bool) {
        self.preserve = preserve;
        if !preserve {
            self.saved.clear();
        }
    }

    /// The format settings. A new default takes effect at once.
    pub fn set_formats(&mut self, default: Option<Format>, cycle: Vec<Format>, revert: bool) {
        if default != self.default_format {
            self.format = default;
        }
        self.default_format = default;
        self.cycle = cycle;
        self.revert = revert;
    }

    /// The paste format now.
    pub fn format(&self) -> Option<Format> {
        self.format
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    fn view(&self, s: &Session) -> View {
        let entry = s.entry();
        View {
            entry,
            channel: s.channel,
            clips: s.clips,
            action: s.action,
            backwards: s.backwards,
            on_clip: matches!(entry, Some(Entry::Clip(_))),
            format: self.format,
            help: s.help,
            multi: s.multi,
            join: s.join,
        }
    }

    /// The clip index to show first in `channel`, which has `clips` clips.
    fn saved_in(&self, channel: u32, clips: usize) -> usize {
        self.saved.get(&channel).map_or(0, |&i| i.min(clips.saturating_sub(1)))
    }

    /// Opens paste mode over the `clips` clips of `channel`. `live`: the
    /// clipboard holds something that isn't a recorded clip; it comes first
    /// and is selected.
    pub fn start(&mut self, channel: u32, clips: usize, live: bool) -> View {
        let next = self.start_next.take().filter(|&(c, i)| c == channel && i < clips).map(|(_, i)| i);
        let pos = match next {
            Some(i) => i + live as usize,
            None if live || clips == 0 || !self.preserve => 0,
            None => self.saved_in(channel, clips),
        };
        let s = Session {
            channel,
            clips,
            live,
            pos,
            action: Action::Paste,
            backwards: false,
            help: false,
            multi: false,
            join: None,
        };
        self.session = Some(s);
        self.view(&s)
    }

    /// Up or Down: shows `channel`, with `clips` clips, where paste mode was
    /// last in it. The channel left remembers its place. None if paste mode
    /// isn't open.
    pub fn switch(&mut self, channel: u32, clips: usize) -> Option<View> {
        let mut s = self.session?;
        if let Some(i) = s.clip() {
            self.saved.insert(s.channel, i);
        }
        s.channel = channel;
        s.clips = clips;
        s.pos = if clips == 0 { 0 } else { self.saved_in(channel, clips) + s.live as usize };
        s.help = false;
        s.join = None;
        self.session = Some(s);
        Some(self.view(&s))
    }

    /// The format after `self.format` in the Z cycle: none, the cycle's
    /// formats, then the default if the cycle doesn't have it.
    fn next_format(&self) -> Option<Format> {
        let mut seq: Vec<Option<Format>> = vec![None];
        seq.extend(self.cycle.iter().map(|&f| Some(f)));
        if !seq.contains(&self.default_format) {
            seq.push(self.default_format);
        }
        let at = seq.iter().position(|&f| f == self.format).map_or(0, |i| i + 1);
        seq[at % seq.len()]
    }

    /// Paste mode closed in `channel`: the start position for next time, and
    /// the format. Without `preserve`, every channel starts at its newest clip.
    fn finish(&mut self, channel: u32, clip: Option<usize>) {
        if !self.preserve {
            self.saved.clear();
        } else if let Some(i) = clip {
            self.saved.insert(channel, i);
        }
        if self.revert {
            self.format = self.default_format;
        }
    }

    /// Handles a key; None if paste mode isn't open.
    pub fn key(&mut self, key: Key) -> Option<Step> {
        let mut s = self.session?;
        let mut effect = Effect::None;
        let mut close = false;
        if key != Key::Help {
            s.help = false;
        }
        // Only these keep a join going.
        if !matches!(key, Key::Join | Key::NextFormat | Key::Help | Key::MultiPaste) {
            s.join = None;
        }
        match (s.action, key) {
            (_, Key::Cycle) => {
                s.action = match s.action {
                    Action::Paste | Action::DeleteAll => Action::Cancel,
                    // The rest act on a clip: not on Live or nothing.
                    Action::Cancel if s.clip().is_some() => Action::Delete,
                    Action::Cancel => Action::Cancel,
                    Action::Delete => Action::Move,
                    Action::Move => Action::Copy,
                    Action::Copy => Action::DeleteAll,
                };
            }
            // As in the original, once X is pressed only X does anything.
            (Action::Cancel | Action::Delete | Action::Move | Action::Copy | Action::DeleteAll, _) => {}
            (Action::Paste, Key::ChannelUp) => effect = Effect::Channel(1),
            (Action::Paste, Key::ChannelDown) => effect = Effect::Channel(-1),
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
            (Action::Paste, Key::NextFormat) => self.format = self.next_format(),
            (Action::Paste, Key::Help) => s.help = !s.help,
            (Action::Paste, Key::Search) => effect = Effect::Search,
            (Action::Paste, Key::Fix) => {
                if let Some(i) = s.clip() {
                    effect = Effect::ToggleFixed(i);
                }
            }
            (Action::Paste, Key::MoveFirst) => {
                if let Some(i) = s.clip() {
                    effect = Effect::MoveToFirst(i);
                }
            }
            (Action::Paste, Key::ToSystem | Key::Export | Key::Tag | Key::Edit) => {
                if let Some(i) = s.clip() {
                    effect = match key {
                        Key::ToSystem => Effect::ToSystem(i),
                        Key::Export => Effect::Export(i),
                        Key::Edit => Effect::Edit(i),
                        _ => Effect::Tag(i),
                    };
                    close = true;
                }
            }
            (Action::Paste, Key::Join) => {
                if let Some(i) = s.clip() {
                    effect = Effect::Join { from: i, to: s.join.unwrap_or(i) + 1 };
                }
            }
            (Action::Paste, Key::MultiPaste) => {
                let outcome = match (s.entry(), s.join) {
                    (Some(Entry::Live), _) => Some(Outcome::PasteLive),
                    (Some(Entry::Clip(from)), Some(to)) => Some(Outcome::PasteJoined { from, to, format: self.format }),
                    (Some(Entry::Clip(index)), None) => Some(Outcome::Paste { index, pop: false, format: self.format }),
                    (None, _) => None,
                };
                if let Some(o) = outcome {
                    effect = Effect::Paste(o);
                    s.multi = true;
                    // As after any paste: the start position and the format.
                    self.finish(s.channel, s.clip());
                }
            }
        }
        if close {
            self.session = None;
            self.finish(s.channel, s.clip());
            return Some(Step { view: None, effect });
        }
        self.session = Some(s);
        Some(Step { view: Some(self.view(&s)), effect })
    }

    /// J was allowed: the clip shown is joined down to clip `to`. None if
    /// paste mode isn't open or `to` isn't a clip older than the one shown.
    pub fn join(&mut self, to: usize) -> Option<View> {
        let mut s = self.session?;
        let shown = s.clip()?;
        if to <= shown || to >= s.clips {
            return None;
        }
        s.join = Some(to);
        self.session = Some(s);
        Some(self.view(&s))
    }

    /// Shows clip `index` (after the app moved it with Q).
    pub fn select(&mut self, index: usize) -> Option<View> {
        let mut s = self.session?;
        if index < s.clips {
            s.pos = index + s.live as usize;
        }
        self.session = Some(s);
        Some(self.view(&s))
    }

    /// Ctrl was released: closes paste mode and says what to do. `shift`: Shift
    /// was held, which makes a paste a pop (paste, then delete).
    pub fn release(&mut self, shift: bool) -> Outcome {
        let Some(s) = self.session.take() else { return Outcome::Nothing };
        let outcome = match (s.action, s.entry()) {
            (Action::Cancel, _) => Outcome::Cancelled,
            (_, None) => Outcome::Nothing,
            (Action::Paste, _) if s.multi => Outcome::Closed,
            (Action::Paste, Some(Entry::Live)) => Outcome::PasteLive,
            // A pop deletes nothing for a join.
            (Action::Paste, Some(Entry::Clip(from))) if s.join.is_some() => {
                Outcome::PasteJoined { from, to: s.join.unwrap_or(from), format: self.format }
            }
            (Action::Paste, Some(Entry::Clip(index))) => Outcome::Paste { index, pop: shift, format: self.format },
            (Action::Delete, Some(Entry::Clip(index))) => Outcome::Delete { index },
            (Action::Move, Some(Entry::Clip(index))) => Outcome::Move { index },
            (Action::Copy, Some(Entry::Clip(index))) => Outcome::Copy { index },
            (Action::DeleteAll, Some(Entry::Clip(_))) => Outcome::DeleteAll,
            // Cycle goes past Cancel only on a clip.
            (_, Some(Entry::Live)) => Outcome::Cancelled,
        };
        let saved = self.saved.get(&s.channel).copied().unwrap_or(0);
        // Cancel keeps the start position (decided in M2); the app reports a
        // confirmed Delete all with `channel_cleared`.
        let start = match outcome {
            // After a pop the next older clip slides into this index.
            Outcome::Paste { index, .. } | Outcome::PasteJoined { from: index, .. } => Some(index),
            Outcome::PasteLive => Some(0),
            // A clip that leaves this channel shifts the newer ones down.
            Outcome::Delete { index } | Outcome::Move { index } if index < saved => Some(saved - 1),
            _ => None,
        };
        self.finish(s.channel, start);
        outcome
    }

    /// Closes paste mode without doing anything (Ctrl release missed, session
    /// locked). Returns whether it was open.
    pub fn abort(&mut self) -> bool {
        let Some(s) = self.session.take() else { return false };
        self.finish(s.channel, None);
        true
    }

    /// A new clip was recorded in `channel`: paste mode starts at its newest
    /// clip there.
    pub fn clip_added(&mut self, channel: u32) {
        self.saved.remove(&channel);
        if let Some((c, i)) = &mut self.start_next
            && *c == channel
        {
            *i += 1;
        }
    }

    /// The next paste mode in `channel` starts on clip `index`, once.
    pub fn start_at(&mut self, channel: u32, index: usize) {
        self.start_next = Some((channel, index));
    }

    /// A clip was moved or copied to the front of `channel`: the clip paste
    /// mode was at there is one further back now.
    pub fn clip_inserted(&mut self, channel: u32) {
        if let Some(i) = self.saved.get_mut(&channel) {
            *i += 1;
        }
    }

    /// Clip `index` left `channel` (moved away, or deleted outside paste mode).
    pub fn clip_removed(&mut self, channel: u32, index: usize) {
        if let Some(i) = self.saved.get_mut(&channel)
            && index < *i
        {
            *i -= 1;
        }
    }

    /// Channels were deleted or swapped (the Organizer): the places kept per
    /// channel no longer fit.
    pub fn forget_channels(&mut self) {
        self.saved.clear();
    }

    /// Every clip of `channel` was deleted.
    pub fn channel_cleared(&mut self, channel: u32) {
        self.saved.remove(&channel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Key::*;

    fn paste(index: usize) -> Outcome {
        Outcome::Paste { index, pop: false, format: None }
    }

    fn pop(index: usize) -> Outcome {
        Outcome::Paste { index, pop: true, format: None }
    }

    /// Runs a session in channel 0: `start(0, clips, live)`, the keys, then release.
    fn run(pm: &mut PasteMode, clips: usize, live: bool, keys: &[Key], shift: bool) -> Outcome {
        pm.start(0, clips, live);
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
        assert_eq!(run(&mut fresh(), 5, false, &[], false), paste(0));
    }

    #[test]
    fn trigger_v_v_pastes_the_third_newest() {
        assert_eq!(run(&mut fresh(), 5, false, &[Next, Next], false), paste(2));
    }

    #[test]
    fn wraps_at_both_ends() {
        assert_eq!(run(&mut fresh(), 3, false, &[Next, Next, Next], false), paste(0));
        assert_eq!(run(&mut fresh(), 3, false, &[Prev], false), paste(2));
        assert_eq!(run(&mut fresh(), 1, false, &[Next, Prev, Next], false), paste(0));
    }

    #[test]
    fn x_cancels_and_x_x_deletes() {
        let mut pm = fresh();
        assert_eq!(run(&mut pm, 3, false, &[Next, Cycle], false), Outcome::Cancelled);
        assert_eq!(run(&mut pm, 3, false, &[Next, Cycle, Cycle], false), Outcome::Delete { index: 1 });
        // Then Move, Copy, Delete all, and back to Cancel.
        assert_eq!(run(&mut pm, 3, false, &[Next, Cycle, Cycle, Cycle], false), Outcome::Move { index: 1 });
        assert_eq!(run(&mut pm, 3, false, &[Next, Cycle, Cycle, Cycle, Cycle], false), Outcome::Copy { index: 1 });
        assert_eq!(run(&mut pm, 3, false, &[Cycle; 5], false), Outcome::DeleteAll);
        assert_eq!(run(&mut pm, 3, false, &[Cycle; 6], false), Outcome::Cancelled);
        assert_eq!(run(&mut pm, 3, false, &[Cycle; 7], false), Outcome::Delete { index: 0 });
        // Shift doesn't turn a cancel or delete into anything else.
        assert_eq!(run(&mut pm, 3, false, &[Cycle], true), Outcome::Cancelled);
    }

    #[test]
    fn after_x_only_x_works() {
        let mut pm = fresh();
        pm.start(0, 5, false);
        pm.key(Cycle);
        for k in
            [Next, Next, Prev, Newest, Digit(3), ToggleDirection, NextFormat, Fix, MoveFirst, ToSystem, Help, ChannelUp]
        {
            assert_eq!(pm.key(k).unwrap().effect, Effect::None);
        }
        let v = pm.key(Cycle).unwrap().view.unwrap();
        assert_eq!(
            (v.entry, v.action, v.backwards, v.format, v.help),
            (Some(Entry::Clip(0)), Action::Delete, false, None, false)
        );
        assert_eq!(pm.release(false), Outcome::Delete { index: 0 });
    }

    #[test]
    fn j_builds_up_a_join() {
        let mut pm = fresh();
        pm.start(0, 5, false);
        pm.key(Next).unwrap();
        // J asks the app; nothing is joined until it says yes.
        assert_eq!(pm.key(Join).unwrap().effect, Effect::Join { from: 1, to: 2 });
        assert_eq!(pm.join(2).unwrap().join, Some(2));
        assert_eq!(pm.key(Join).unwrap().effect, Effect::Join { from: 1, to: 3 });
        assert_eq!(pm.join(3).unwrap().join, Some(3));
        // Z keeps it, and the format goes with it.
        pm.set_formats(None, vec![Format::Uppercase], false);
        assert_eq!(pm.key(NextFormat).unwrap().view.unwrap().join, Some(3));
        // Shift (pop) deletes nothing for a join.
        assert_eq!(pm.release(true), Outcome::PasteJoined { from: 1, to: 3, format: Some(Format::Uppercase) });
    }

    #[test]
    fn join_refuses_what_isnt_older() {
        let mut pm = fresh();
        pm.start(0, 3, false);
        pm.key(Next).unwrap();
        assert_eq!(pm.join(1), None);
        assert_eq!(pm.join(3), None);
        // At the oldest clip, J names one past it; the app says no.
        pm.key(Next).unwrap();
        assert_eq!(pm.key(Join).unwrap().effect, Effect::Join { from: 2, to: 3 });
        // On Live or with nothing to paste, J does nothing.
        pm.start(0, 3, true);
        assert_eq!(pm.key(Join).unwrap().effect, Effect::None);
        pm.start(0, 0, false);
        assert_eq!(pm.key(Join).unwrap().effect, Effect::None);
    }

    #[test]
    fn moving_or_x_ends_a_join() {
        let mut pm = fresh();
        for (k, then) in [(Next, paste(1)), (Prev, paste(4)), (Newest, paste(0)), (Cycle, Outcome::Cancelled)] {
            pm.start(0, 5, false);
            pm.key(Join).unwrap();
            pm.join(1).unwrap();
            assert_eq!(pm.key(k).unwrap().view.unwrap().join, None, "{k:?}");
            assert_eq!(pm.release(false), then, "{k:?}");
            pm.saved.clear();
        }
        // Up and Down too.
        pm.start(0, 5, false);
        pm.key(Join).unwrap();
        pm.join(1).unwrap();
        assert_eq!(pm.switch(1, 4).unwrap().join, None);
    }

    #[test]
    fn enter_pastes_a_join_and_keeps_it() {
        let mut pm = fresh();
        pm.start(0, 5, false);
        pm.key(Join).unwrap();
        pm.join(1).unwrap();
        let step = pm.key(MultiPaste).unwrap();
        assert_eq!(step.effect, Effect::Paste(Outcome::PasteJoined { from: 0, to: 1, format: None }));
        assert_eq!(step.view.unwrap().join, Some(1));
        assert_eq!(pm.release(false), Outcome::Closed);
    }

    #[test]
    fn start_at_is_used_once() {
        let mut pm = PasteMode::new(false);
        pm.start_at(1, 3);
        assert_eq!(pm.start(0, 5, false).entry, Some(Entry::Clip(0)), "another channel");
        pm.abort();
        pm.start_at(1, 3);
        pm.clip_added(1);
        assert_eq!(pm.start(1, 6, false).entry, Some(Entry::Clip(4)), "moved down by the new clip");
        pm.abort();
        assert_eq!(pm.start(1, 6, false).entry, Some(Entry::Clip(0)), "only once");
        pm.abort();
        // An unrecorded clipboard comes first, but the clip is still shown.
        pm.start_at(0, 2);
        assert_eq!(pm.start(0, 5, true).entry, Some(Entry::Clip(2)));
    }

    #[test]
    fn shift_pops() {
        assert_eq!(run(&mut fresh(), 4, false, &[Next], true), pop(1));
    }

    #[test]
    fn newest_and_digits() {
        let mut pm = PasteMode::new(false);
        assert_eq!(run(&mut pm, 20, false, &[Digit(5)], false), paste(5));
        assert_eq!(run(&mut pm, 20, false, &[Digit(5), Digit(9)], false), paste(14));
        assert_eq!(run(&mut pm, 20, false, &[Next, Next, Newest], false), paste(0));
        // `-` flips the direction; jumps wrap.
        assert_eq!(run(&mut pm, 20, false, &[ToggleDirection, Digit(3)], false), paste(17));
        assert_eq!(run(&mut pm, 20, false, &[ToggleDirection, ToggleDirection, Digit(3)], false), paste(3));
        assert_eq!(run(&mut pm, 4, false, &[Digit(9)], false), paste(1));
        // The direction doesn't carry over to the next session.
        let v = pm.start(0, 20, false);
        assert!(!v.backwards);
    }

    #[test]
    fn empty_channel() {
        let mut pm = fresh();
        let v = pm.start(0, 0, false);
        assert_eq!(v.entry, None);
        assert!(!v.on_clip);
        for k in [Next, Prev, Newest, Digit(4), Fix, MoveFirst, ToSystem, Export, Tag, MultiPaste] {
            let step = pm.key(k).unwrap();
            assert_eq!((step.view.unwrap().entry, step.effect), (None, Effect::None), "{k:?}");
        }
        assert_eq!(pm.release(false), Outcome::Nothing);
        assert_eq!(run(&mut pm, 0, false, &[Cycle, Cycle], false), Outcome::Cancelled);
    }

    #[test]
    fn live_entry_comes_first() {
        let mut pm = fresh();
        let v = pm.start(0, 3, true);
        assert_eq!((v.entry, v.on_clip), (Some(Entry::Live), false));
        assert_eq!(pm.release(true), Outcome::PasteLive);
        // V moves to the newest clip; wrapping comes back to Live.
        assert_eq!(run(&mut pm, 3, true, &[Next], false), paste(0));
        assert_eq!(run(&mut pm, 3, true, &[Next, Next, Next, Next], false), Outcome::PasteLive);
        assert_eq!(run(&mut pm, 3, true, &[Prev], false), paste(2));
        assert_eq!(run(&mut pm, 3, true, &[Newest], false), paste(0));
        // Live can't be deleted, moved or copied: X keeps Cancel.
        assert_eq!(run(&mut pm, 3, true, &[Cycle, Cycle], false), Outcome::Cancelled);
        assert_eq!(run(&mut pm, 3, true, &[Cycle; 5], false), Outcome::Cancelled);
        // An empty channel with something unrecorded on the clipboard.
        assert_eq!(run(&mut pm, 0, true, &[Next, Newest], false), Outcome::PasteLive);
        // The clip keys do nothing on Live.
        pm.start(0, 3, true);
        for k in [Fix, MoveFirst, ToSystem, Export, Tag] {
            assert_eq!(pm.key(k).unwrap().effect, Effect::None, "{k:?}");
        }
        assert!(pm.is_active());
        pm.abort();
    }

    #[test]
    fn preserve_position_on() {
        let mut pm = fresh();
        assert_eq!(run(&mut pm, 5, false, &[Next, Next], false), paste(2));
        // The next session starts on the pasted clip.
        assert_eq!(pm.start(0, 5, false).entry, Some(Entry::Clip(2)));
        assert_eq!(pm.release(false), paste(2));
        // Cancel keeps it.
        assert_eq!(run(&mut pm, 5, false, &[Next, Cycle], false), Outcome::Cancelled);
        assert_eq!(pm.start(0, 5, false).entry, Some(Entry::Clip(2)));
        pm.abort();
        // Deleting a newer clip shifts it down by one.
        assert_eq!(run(&mut pm, 5, false, &[Prev, Prev, Cycle, Cycle], false), Outcome::Delete { index: 0 });
        assert_eq!(pm.start(0, 4, false).entry, Some(Entry::Clip(1)));
        pm.abort();
        // A new capture resets it.
        pm.clip_added(0);
        assert_eq!(pm.start(0, 5, false).entry, Some(Entry::Clip(0)));
        pm.abort();
    }

    #[test]
    fn preserve_position_is_clamped_and_skipped_for_live() {
        let mut pm = fresh();
        assert_eq!(run(&mut pm, 5, false, &[Prev], true), pop(4));
        // The popped clip is gone: start at the new oldest.
        assert_eq!(pm.start(0, 4, false).entry, Some(Entry::Clip(3)));
        pm.abort();
        // Something unrecorded on the clipboard always starts on Live.
        assert_eq!(pm.start(0, 4, true).entry, Some(Entry::Live));
        assert_eq!(pm.release(false), Outcome::PasteLive);
        assert_eq!(pm.start(0, 4, false).entry, Some(Entry::Clip(0)));
        pm.abort();
    }

    #[test]
    fn preserve_position_off() {
        let mut pm = PasteMode::new(false);
        assert_eq!(run(&mut pm, 5, false, &[Next, Next], false), paste(2));
        assert_eq!(pm.start(0, 5, false).entry, Some(Entry::Clip(0)));
    }

    #[test]
    fn keys_and_release_without_session() {
        let mut pm = fresh();
        assert_eq!(pm.key(Next), None);
        assert_eq!(pm.select(0), None);
        assert_eq!(pm.release(false), Outcome::Nothing);
        assert!(!pm.abort());
        pm.start(0, 1, false);
        assert!(pm.is_active());
        assert!(pm.abort());
        assert!(!pm.is_active());
    }

    /// The original's three formats, in its order.
    fn with_formats(default: Option<Format>, revert: bool) -> PasteMode {
        let mut pm = fresh();
        pm.set_formats(default, vec![Format::Common, Format::TrimFormatting, Format::SentenceCase], revert);
        pm
    }

    #[test]
    fn z_cycles_formats_and_they_last() {
        let mut pm = with_formats(None, false);
        pm.start(0, 3, false);
        let f = |pm: &mut PasteMode| pm.key(NextFormat).unwrap().view.unwrap().format;
        assert_eq!(f(&mut pm), Some(Format::Common));
        assert_eq!(f(&mut pm), Some(Format::TrimFormatting));
        assert_eq!(f(&mut pm), Some(Format::SentenceCase));
        assert_eq!(f(&mut pm), None);
        assert_eq!(f(&mut pm), Some(Format::Common));
        assert_eq!(f(&mut pm), Some(Format::TrimFormatting));
        assert_eq!(pm.release(false), Outcome::Paste { index: 0, pop: false, format: Some(Format::TrimFormatting) });
        // Without revert, the format stays for the next paste mode.
        assert_eq!(pm.start(0, 3, false).format, Some(Format::TrimFormatting));
        assert_eq!(pm.release(false), Outcome::Paste { index: 0, pop: false, format: Some(Format::TrimFormatting) });
    }

    #[test]
    fn revert_goes_back_to_the_default() {
        let mut pm = with_formats(Some(Format::Uppercase), true);
        assert_eq!(pm.start(0, 3, false).format, Some(Format::Uppercase));
        // A default outside the cycle comes after it.
        let seq: Vec<_> = (0..5).map(|_| pm.key(NextFormat).unwrap().view.unwrap().format).collect();
        assert_eq!(
            seq,
            [
                None,
                Some(Format::Common),
                Some(Format::TrimFormatting),
                Some(Format::SentenceCase),
                Some(Format::Uppercase)
            ]
        );
        pm.key(NextFormat);
        assert_eq!(pm.release(false), Outcome::Paste { index: 0, pop: false, format: None });
        assert_eq!(pm.format(), Some(Format::Uppercase));
        // Cancel, abort and the closing keys revert too.
        pm.start(0, 3, false);
        pm.key(NextFormat);
        pm.abort();
        assert_eq!(pm.format(), Some(Format::Uppercase));
        pm.start(0, 3, false);
        pm.key(NextFormat);
        pm.key(ToSystem);
        assert_eq!(pm.format(), Some(Format::Uppercase));
        // A new default applies at once; the same default leaves Z's choice.
        pm.set_formats(Some(Format::Uppercase), vec![], false);
        pm.start(0, 3, false);
        pm.key(NextFormat);
        pm.abort();
        pm.set_formats(Some(Format::Uppercase), vec![], false);
        assert_eq!(pm.format(), None);
        pm.set_formats(Some(Format::Lowercase), vec![], false);
        assert_eq!(pm.format(), Some(Format::Lowercase));
    }

    #[test]
    fn space_and_q_report_the_clip() {
        let mut pm = fresh();
        pm.start(0, 5, true);
        pm.key(Next);
        pm.key(Next);
        let s = pm.key(Fix).unwrap();
        assert_eq!((s.effect, s.view.unwrap().entry), (Effect::ToggleFixed(1), Some(Entry::Clip(1))));
        assert_eq!(pm.key(MoveFirst).unwrap().effect, Effect::MoveToFirst(1));
        // The app moved it to index 0 and selects it there.
        assert_eq!(pm.select(0).unwrap().entry, Some(Entry::Clip(0)));
        assert_eq!(pm.select(9).unwrap().entry, Some(Entry::Clip(0)));
        assert_eq!(pm.release(false), paste(0));
    }

    #[test]
    fn s_e_t_h_close_on_the_clip() {
        for (k, e) in [
            (ToSystem, Effect::ToSystem(2)),
            (Export, Effect::Export(2)),
            (Tag, Effect::Tag(2)),
            (Edit, Effect::Edit(2)),
        ] {
            let mut pm = fresh();
            pm.start(0, 5, false);
            pm.key(Digit(2));
            assert_eq!(pm.key(k).unwrap(), Step { view: None, effect: e });
            assert!(!pm.is_active());
            assert_eq!(pm.release(false), Outcome::Nothing);
            // The next paste mode starts there.
            assert_eq!(pm.start(0, 5, false).entry, Some(Entry::Clip(2)));
        }
    }

    #[test]
    fn enter_pastes_and_stays_then_release_closes() {
        let mut pm = with_formats(None, false);
        pm.start(0, 4, false);
        pm.key(Next);
        pm.key(NextFormat);
        let s = pm.key(MultiPaste).unwrap();
        assert_eq!(s.effect, Effect::Paste(Outcome::Paste { index: 1, pop: false, format: Some(Format::Common) }));
        let v = s.view.unwrap();
        assert!(v.multi && v.entry == Some(Entry::Clip(1)));
        pm.key(Next);
        assert_eq!(
            pm.key(MultiPaste).unwrap().effect,
            Effect::Paste(Outcome::Paste { index: 2, pop: false, format: Some(Format::Common) })
        );
        // Releasing Ctrl doesn't paste a third time, even with Shift.
        assert_eq!(pm.release(true), Outcome::Closed);
        assert_eq!(pm.start(0, 4, false).entry, Some(Entry::Clip(2)));
        // X after a multi-paste still cancels; on Live, Enter pastes it as is.
        pm.key(MultiPaste);
        pm.key(Cycle);
        assert_eq!(pm.release(false), Outcome::Cancelled);
        pm.start(0, 4, true);
        assert_eq!(pm.key(MultiPaste).unwrap().effect, Effect::Paste(Outcome::PasteLive));
        assert_eq!(pm.release(false), Outcome::Closed);
    }

    #[test]
    fn f1_shows_help_until_another_key() {
        let mut pm = fresh();
        pm.start(0, 3, false);
        assert!(pm.key(Help).unwrap().view.unwrap().help);
        assert!(!pm.key(Help).unwrap().view.unwrap().help);
        pm.key(Help);
        let v = pm.key(Next).unwrap().view.unwrap();
        assert!(!v.help && v.entry == Some(Entry::Clip(1)));
        assert!(!pm.start(0, 3, false).help);
    }

    #[test]
    fn up_and_down_ask_for_a_channel() {
        let mut pm = fresh();
        let v = pm.start(0, 3, false);
        assert_eq!((v.channel, v.clips), (0, 3));
        assert_eq!(pm.key(ChannelUp).unwrap().effect, Effect::Channel(1));
        assert_eq!(pm.key(ChannelDown).unwrap().effect, Effect::Channel(-1));
        // Not after X.
        pm.key(Cycle);
        assert_eq!(pm.key(ChannelUp).unwrap().effect, Effect::None);
        pm.abort();
        assert_eq!(pm.switch(1, 3), None, "not open");
    }

    #[test]
    fn f_asks_for_search_and_keeps_paste_mode_open() {
        let mut pm = fresh();
        pm.start(0, 3, false);
        pm.key(Next);
        let step = pm.key(Search).unwrap();
        assert_eq!(step.effect, Effect::Search);
        assert_eq!(step.view.unwrap().entry, Some(Entry::Clip(1)));
        assert!(pm.is_active());
        // Back to paste mode on a match in another channel.
        pm.switch(2, 4).unwrap();
        assert_eq!(pm.select(3).unwrap().entry, Some(Entry::Clip(3)));
        assert_eq!(pm.release(false), paste(3));
        // Ended from the search box: the start position stays.
        pm.start(0, 3, false);
        pm.key(Search);
        assert!(pm.abort());
        assert_eq!(pm.start(0, 3, false).entry, Some(Entry::Clip(1)));
        // Not after X.
        pm.key(Cycle);
        assert_eq!(pm.key(Search).unwrap().effect, Effect::None);
    }

    #[test]
    fn each_channel_remembers_its_place() {
        let mut pm = fresh();
        pm.start(0, 5, false);
        pm.key(Next);
        pm.key(Next);
        // To channel 2 (4 clips): its newest clip.
        let v = pm.switch(2, 4).unwrap();
        assert_eq!((v.channel, v.clips, v.entry), (2, 4, Some(Entry::Clip(0))));
        pm.key(Next);
        // Back to channel 0: where it was.
        assert_eq!(pm.switch(0, 5).unwrap().entry, Some(Entry::Clip(2)));
        assert_eq!(pm.switch(2, 4).unwrap().entry, Some(Entry::Clip(1)));
        // An empty channel shows nothing; Live stays first in every channel.
        assert_eq!(pm.switch(3, 0).unwrap().entry, None);
        assert_eq!(pm.release(false), Outcome::Nothing);
        // Pasting in channel 2 makes the next paste mode there start on it.
        assert_eq!(run_in(&mut pm, 2, 4, &[Next], false), paste(2));
        assert_eq!(pm.start(2, 4, false).entry, Some(Entry::Clip(2)));
        assert_eq!(pm.switch(0, 5).unwrap().entry, Some(Entry::Clip(2)));
        pm.abort();
        pm.start(1, 2, true);
        let v = pm.switch(0, 5).unwrap();
        assert_eq!(v.entry, Some(Entry::Clip(2)));
        assert_eq!(pm.key(Newest).unwrap().view.unwrap().entry, Some(Entry::Clip(0)));
        assert_eq!(pm.key(Prev).unwrap().view.unwrap().entry, Some(Entry::Live));
        assert_eq!(pm.switch(3, 0).unwrap().entry, Some(Entry::Live));
        pm.abort();
        // A new clip in channel 0 resets only channel 0.
        pm.clip_added(0);
        assert_eq!(pm.start(0, 6, false).entry, Some(Entry::Clip(0)));
        pm.abort();
        assert_eq!(pm.start(2, 4, false).entry, Some(Entry::Clip(2)));
        pm.abort();
        // Clips moved in, moved out, or all deleted.
        pm.clip_inserted(2);
        assert_eq!(pm.start(2, 5, false).entry, Some(Entry::Clip(3)));
        pm.abort();
        pm.clip_removed(2, 0);
        pm.clip_removed(2, 5);
        assert_eq!(pm.start(2, 4, false).entry, Some(Entry::Clip(2)));
        pm.abort();
        pm.channel_cleared(2);
        assert_eq!(pm.start(2, 4, false).entry, Some(Entry::Clip(0)));
        pm.abort();
    }

    #[test]
    fn without_preserve_switches_remember_only_within_a_paste_mode() {
        let mut pm = PasteMode::new(false);
        pm.start(0, 5, false);
        pm.key(Next);
        pm.switch(1, 3);
        assert_eq!(pm.switch(0, 5).unwrap().entry, Some(Entry::Clip(1)));
        pm.abort();
        assert_eq!(pm.start(0, 5, false).entry, Some(Entry::Clip(0)));
        assert_eq!(pm.switch(1, 3).unwrap().entry, Some(Entry::Clip(0)));
        pm.abort();
    }

    #[test]
    fn move_and_delete_all_and_the_start_position() {
        let mut pm = fresh();
        assert_eq!(run(&mut pm, 5, false, &[Digit(3)], false), paste(3));
        // Moving a newer clip away shifts the start down by one; copying doesn't.
        assert_eq!(
            run(&mut pm, 5, false, &[Prev, Prev, Cycle, Cycle, Cycle, Cycle], false),
            Outcome::Copy { index: 1 }
        );
        assert_eq!(pm.start(0, 5, false).entry, Some(Entry::Clip(3)));
        pm.abort();
        assert_eq!(run(&mut pm, 5, false, &[Prev, Prev, Cycle, Cycle, Cycle], false), Outcome::Move { index: 1 });
        assert_eq!(pm.start(0, 4, false).entry, Some(Entry::Clip(2)));
        pm.abort();
        // Delete all leaves the position until the app reports it done.
        assert_eq!(run(&mut pm, 4, false, &[Cycle; 5], false), Outcome::DeleteAll);
        assert_eq!(pm.start(0, 4, false).entry, Some(Entry::Clip(2)));
        pm.abort();
        // On an empty channel X stays on Cancel.
        assert_eq!(run(&mut pm, 0, false, &[Cycle; 5], false), Outcome::Cancelled);
    }

    /// `run` in another channel.
    fn run_in(pm: &mut PasteMode, channel: u32, clips: usize, keys: &[Key], shift: bool) -> Outcome {
        pm.start(channel, clips, false);
        for &k in keys {
            pm.key(k).unwrap();
        }
        pm.release(shift)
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
        assert_eq!(key_for_vk(b'Z' as u32, VK_V), Some(NextFormat));
        assert_eq!(key_for_vk(0x20, VK_V), Some(Fix));
        assert_eq!(key_for_vk(b'Q' as u32, VK_V), Some(MoveFirst));
        assert_eq!(key_for_vk(b'S' as u32, VK_V), Some(ToSystem));
        assert_eq!(key_for_vk(b'E' as u32, VK_V), Some(Export));
        assert_eq!(key_for_vk(b'T' as u32, VK_V), Some(Tag));
        assert_eq!(key_for_vk(0x0D, VK_V), Some(MultiPaste));
        assert_eq!(key_for_vk(0x70, VK_V), Some(Help));
        assert_eq!(key_for_vk(0x26, VK_V), Some(ChannelUp));
        assert_eq!(key_for_vk(0x28, VK_V), Some(ChannelDown));
        assert_eq!(key_for_vk(b'F' as u32, VK_V), Some(Search));
        assert_eq!(key_for_vk(0x25, VK_V), None); // Left
        assert_eq!(key_for_vk(0x71, VK_V), None); // F2
        assert_eq!(key_for_vk(b'H' as u32, VK_V), Some(Edit));
        assert_eq!(key_for_vk(0xA2, VK_V), None); // Ctrl itself
        // Another trigger key: V is then just a letter.
        assert_eq!(key_for_vk(b'B' as u32, b'B' as u32), Some(Next));
        assert_eq!(key_for_vk(VK_V, b'B' as u32), None);
    }
}
