//! Clip data types shared by the store, the capture code and the UI (pure).

/// 128-bit content hash, used to skip a clip identical to the newest one.
pub type Hash = [u8; 16];

/// Channel 0, "Default": the one `max_clips` limits, and where a protected
/// channel's Insert sends a copy (PLAN.md §1.4).
pub const DEFAULT_CHANNEL: u32 = 0;

/// The name PitSwap looks for.
pub const PIT: &str = "pit";

/// A channel whose name starts with `_` asks before it records a copy.
pub fn is_protected(name: &str) -> bool {
    name.starts_with('_')
}

/// The channel PitSwap switches to: the first named "pit" (any case, as in
/// the original).
pub fn find_pit<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<u32> {
    names.into_iter().position(|n| n.trim().eq_ignore_ascii_case(PIT)).map(|i| i as u32)
}

/// A channel's name as stored: trimmed, and its number when left empty, as the
/// original names a new channel.
pub fn channel_name(id: u32, name: &str) -> String {
    let n = name.trim();
    if n.is_empty() { id.to_string() } else { n.to_string() }
}

/// The channel `delta` steps from `current` among `count` channels, wrapping.
pub fn step_channel(current: u32, delta: i32, count: u32) -> u32 {
    if count == 0 {
        return 0;
    }
    (current as i64 + delta as i64).rem_euclid(count as i64) as u32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text = 0,
    Image = 1,
    Files = 2,
    Other = 3,
}

impl Kind {
    pub fn from_i64(v: i64) -> Kind {
        match v {
            0 => Kind::Text,
            1 => Kind::Image,
            2 => Kind::Files,
            _ => Kind::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Image => "image",
            Kind::Files => "files",
            Kind::Other => "other",
        }
    }
}

/// What the UI keeps in memory for each clip: everything except the payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipMeta {
    pub id: i64,
    pub channel: u32,
    /// Milliseconds since the Unix epoch, UTC.
    pub created_utc: i64,
    pub kind: Kind,
    /// Bytes of clipboard data the clip was made from.
    pub size: u64,
    /// What the preview shows: the first `PREVIEW_CHARS` characters of the
    /// text, the file names (`strings::files_preview`), or the image size.
    pub preview: String,
    pub fixed: bool,
    pub tags: String,
    pub hash: Hash,
    /// File name of the process that owned the clipboard, if known.
    pub source_exe: Option<String>,
    /// When a copy from a sensitive program is deleted (ms, UTC); None = kept.
    pub expires_utc: Option<i64>,
}

/// A clip read from the clipboard, ready to be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewClip {
    pub created_utc: i64,
    pub kind: Kind,
    pub size: u64,
    pub preview: String,
    /// The full text (CF_UNICODETEXT). It is stored once, in `clip.text`, and
    /// not repeated as a format.
    pub text: Option<String>,
    /// Other clipboard formats, by name: a registered name, or `CF_<id>` for
    /// a standard format.
    pub formats: Vec<(String, Vec<u8>)>,
    /// A smaller PNG of a large image, for the preview.
    pub thumb: Option<Vec<u8>>,
    pub hash: Hash,
    pub source_exe: Option<String>,
    /// Copied in a program on the `sensitive_apps` list: kept only for
    /// `sensitive_minutes`, and never added to the history.
    pub sensitive: bool,
}

/// What the history keeps of a recorded clip (PLAN.md §1.6): plain text, a
/// file list, or a picture no larger than a preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewHistory {
    pub created_utc: i64,
    pub kind: Kind,
    pub preview: String,
    /// The text; for a file list, the paths, one per line.
    pub text: Option<String>,
    /// A file list's CF_HDROP, or an image's PNG.
    pub data: Option<Vec<u8>>,
    pub source_exe: Option<String>,
}

impl NewHistory {
    /// The bytes it takes in the database.
    pub fn size(&self) -> u64 {
        (self.text.as_ref().map_or(0, String::len) + self.data.as_ref().map_or(0, Vec::len)) as u64
    }
}

/// A history entry as the History window lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub id: i64,
    pub created_utc: i64,
    pub kind: Kind,
    /// Bytes stored.
    pub size: u64,
    pub preview: String,
    /// The full text (file paths for a file list), for searching.
    pub text: Option<String>,
    pub source_exe: Option<String>,
}

/// How many clips a channel keeps, and for how long (0 = no limit). Channel
/// 0's are the `max_clips` and `max_age_days` settings; the other channels'
/// are in the database. Fixed clips are never deleted by them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    pub max_clips: u32,
    pub max_age_days: u32,
}

impl Limits {
    pub fn is_none(&self) -> bool {
        self.max_clips == 0 && self.max_age_days == 0
    }
}

/// Milliseconds in a day, for `keep_days`.
pub const DAY_MS: i64 = 86_400_000;

/// The oldest time a history entry may have with `keep_days` at `now`
/// (milliseconds, UTC); anything older is deleted. `keep_days` 0 means no
/// history: everything goes.
pub fn history_cutoff(now: i64, keep_days: u32) -> i64 {
    if keep_days == 0 { i64::MAX } else { now.saturating_sub(keep_days as i64 * DAY_MS) }
}

/// The oldest time a clip may have in a channel that keeps clips
/// `max_age_days` (ms, UTC); None for no age limit.
pub fn age_cutoff(now: i64, max_age_days: u32) -> Option<i64> {
    (max_age_days > 0).then(|| now.saturating_sub(max_age_days as i64 * DAY_MS))
}

/// How many of a channel's clips (newest first) `limits` would delete at
/// `now`: those past `max_clips` and those older than `max_age_days`, fixed
/// clips never. The store's trims delete the same ones.
pub fn over_limits(clips: &[ClipMeta], limits: Limits, now: i64) -> usize {
    let cutoff = age_cutoff(now, limits.max_age_days);
    clips
        .iter()
        .enumerate()
        .filter(|&(i, c)| {
            !c.fixed
                && ((limits.max_clips > 0 && i >= limits.max_clips as usize)
                    || cutoff.is_some_and(|t| c.created_utc < t))
        })
        .count()
}

// Fixed clips (PLAN.md §1.2): a fixed clip keeps its position counted from
// the newest when clips are added or moved, as in the original. These work on
// any list in channel order (newest first), so the store (ids) and the UI
// (`ClipMeta`) reorder the same way.

/// Rebuilds a list of `len` items: each fixed item at its index, the others
/// filling the free slots in order.
fn arrange<T>(fixed: Vec<(usize, T)>, rest: impl IntoIterator<Item = T>, len: usize) -> Vec<T> {
    let mut fixed = fixed.into_iter().peekable();
    let mut rest = rest.into_iter();
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let i = out.len();
        if fixed.peek().is_some_and(|(at, _)| *at <= i) {
            out.push(fixed.next().expect("peeked").1);
        } else if let Some(r) = rest.next() {
            out.push(r);
        } else if let Some((_, f)) = fixed.next() {
            out.push(f);
        } else {
            break;
        }
    }
    out.extend(fixed.map(|(_, f)| f));
    out.extend(rest);
    out
}

/// `items` with `new` added as the newest: fixed items keep their index, so
/// `new` goes to the first slot that isn't fixed and the others move one older.
pub fn insert_newest<T>(items: Vec<T>, new: T, is_fixed: impl Fn(&T) -> bool) -> Vec<T> {
    let len = items.len() + 1;
    let mut fixed = Vec::new();
    let mut others = Vec::with_capacity(len);
    others.push(new);
    for (i, it) in items.into_iter().enumerate() {
        if is_fixed(&it) {
            fixed.push((i, it));
        } else {
            others.push(it);
        }
    }
    arrange(fixed, others, len)
}

/// `items` with item `index` moved to the front (Q in paste mode). Fixed
/// items keep their index; the moved one, even if fixed, takes the first slot
/// that isn't.
pub fn move_to_front<T>(items: Vec<T>, index: usize, is_fixed: impl Fn(&T) -> bool) -> Vec<T> {
    let len = items.len();
    if index >= len {
        return items;
    }
    let mut fixed = Vec::new();
    let mut others = Vec::with_capacity(len);
    let mut moved = None;
    for (i, it) in items.into_iter().enumerate() {
        if i == index {
            moved = Some(it);
        } else if is_fixed(&it) {
            fixed.push((i, it));
        } else {
            others.push(it);
        }
    }
    arrange(fixed, moved.into_iter().chain(others), len)
}

/// Puts `clips` in the order of `ids` (newest first), as the store reported
/// it. Clips it doesn't list keep their relative order, after the others.
pub fn sort_by_ids(clips: &mut [ClipMeta], ids: &[i64]) {
    let rank = |id: i64| ids.iter().position(|&x| x == id).unwrap_or(usize::MAX);
    // A stable sort keeps the unlisted ones in order.
    clips.sort_by_cached_key(|c| rank(c.id));
}

/// Joins texts one per line, in the order given (oldest first, the order
/// they were copied). One line break at the end of a part is dropped, so a
/// copied line doesn't leave a blank line after it.
pub fn join_texts<S: AsRef<str>>(parts: &[S]) -> String {
    let trimmed: Vec<&str> = parts
        .iter()
        .map(|p| {
            let p = p.as_ref();
            p.strip_suffix("\r\n").or_else(|| p.strip_suffix('\n')).unwrap_or(p)
        })
        .collect();
    trimmed.join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_one_per_line() {
        assert_eq!(join_texts(&["A", "B", "C"]), "A\r\nB\r\nC");
        assert_eq!(join_texts(&["A\r\n", "B\n", "C\r\n"]), "A\r\nB\r\nC");
        // Only one line break is dropped: a blank line meant on purpose stays.
        assert_eq!(join_texts(&["A\n\n", "B"]), "A\n\r\nB");
        assert_eq!(join_texts(&["", "B"]), "\r\nB");
        assert_eq!(join_texts(&["only\n"]), "only");
        assert_eq!(join_texts::<&str>(&[]), "");
    }

    /// Items are letters; upper case means fixed.
    fn fixed(c: &char) -> bool {
        c.is_uppercase()
    }

    fn s(v: Vec<char>) -> String {
        v.into_iter().collect()
    }

    #[test]
    fn insert_without_fixed_goes_first() {
        assert_eq!(s(insert_newest("abc".chars().collect(), 'n', fixed)), "nabc");
        assert_eq!(s(insert_newest(Vec::new(), 'n', fixed)), "n");
    }

    #[test]
    fn insert_keeps_fixed_positions() {
        assert_eq!(s(insert_newest("aBcd".chars().collect(), 'n', fixed)), "nBacd");
        // A fixed newest clip stays newest; the new one comes second.
        assert_eq!(s(insert_newest("Abc".chars().collect(), 'n', fixed)), "Anbc");
        // Neighbouring fixed clips, and a fixed oldest clip.
        assert_eq!(s(insert_newest("aBCdE".chars().collect(), 'n', fixed)), "nBCaEd");
        assert_eq!(s(insert_newest("abC".chars().collect(), 'n', fixed)), "naCb");
        assert_eq!(s(insert_newest("AB".chars().collect(), 'n', fixed)), "ABn");
    }

    /// The original swaps each fixed clip one step newer after an insert,
    /// from the newest to the oldest. `insert_newest` must give the same.
    #[test]
    fn insert_matches_the_original_swaps() {
        let original = |items: &str, new: char| {
            let mut v: Vec<char> = std::iter::once(new).chain(items.chars()).collect();
            for i in 1..v.len() {
                if fixed(&v[i]) {
                    v.swap(i, i - 1);
                }
            }
            s(v)
        };
        for items in ["", "a", "A", "aB", "Ab", "AB", "aBcD", "ABcDe", "abCDEf", "AbCdEf", "aaBBaa"] {
            assert_eq!(s(insert_newest(items.chars().collect(), 'n', fixed)), original(items, 'n'), "{items}");
        }
    }

    #[test]
    fn move_to_front_keeps_fixed_positions() {
        assert_eq!(s(move_to_front("abcd".chars().collect(), 2, fixed)), "cabd");
        assert_eq!(s(move_to_front("aBcd".chars().collect(), 3, fixed)), "dBac");
        assert_eq!(s(move_to_front("Abcd".chars().collect(), 2, fixed)), "Acbd");
        // A fixed clip moves too, to the first free slot.
        assert_eq!(s(move_to_front("abCd".chars().collect(), 2, fixed)), "Cabd");
        assert_eq!(s(move_to_front("AbCd".chars().collect(), 2, fixed)), "ACbd");
        assert_eq!(s(move_to_front("abc".chars().collect(), 0, fixed)), "abc");
        assert_eq!(s(move_to_front("abc".chars().collect(), 9, fixed)), "abc");
    }

    #[test]
    fn channel_names() {
        assert!(is_protected("_secret"));
        assert!(!is_protected("secret_"));
        assert_eq!(find_pit(["Default", "work", "Pit", "pit"]), Some(2));
        assert_eq!(find_pit(["Default", "pits"]), None);
        assert_eq!(channel_name(3, "  "), "3");
        assert_eq!(channel_name(3, " work "), "work");
        assert_eq!(step_channel(0, 1, 3), 1);
        assert_eq!(step_channel(2, 1, 3), 0);
        assert_eq!(step_channel(0, -1, 3), 2);
        assert_eq!(step_channel(0, -1, 1), 0);
        assert_eq!(step_channel(5, 1, 0), 0);
    }

    #[test]
    fn history_cutoff_and_size() {
        assert_eq!(history_cutoff(10 * DAY_MS, 3), 7 * DAY_MS);
        assert_eq!(history_cutoff(DAY_MS, 30), -29 * DAY_MS);
        assert_eq!(history_cutoff(5, 0), i64::MAX);
        assert_eq!(age_cutoff(10 * DAY_MS, 3), Some(7 * DAY_MS));
        assert_eq!(age_cutoff(10 * DAY_MS, 0), None);
        assert!(Limits::default().is_none());
        assert!(!Limits { max_clips: 0, max_age_days: 1 }.is_none());
        let h = NewHistory {
            created_utc: 0,
            kind: Kind::Files,
            preview: String::new(),
            text: Some("ab".into()),
            data: Some(vec![0; 5]),
            source_exe: None,
        };
        assert_eq!(h.size(), 7);
    }

    #[test]
    fn sort_by_store_order() {
        let meta = |id| ClipMeta {
            id,
            channel: 0,
            created_utc: 0,
            kind: Kind::Text,
            size: 0,
            preview: String::new(),
            fixed: false,
            tags: String::new(),
            hash: [0; 16],
            source_exe: None,
            expires_utc: None,
        };
        let mut clips: Vec<ClipMeta> = [1, 2, 3, 4, 5].into_iter().map(meta).collect();
        sort_by_ids(&mut clips, &[3, 1, 9, 2]);
        assert_eq!(clips.iter().map(|c| c.id).collect::<Vec<_>>(), [3, 1, 2, 4, 5]);

        // Limits: newest first, created at id days; clip 4 (index 3) fixed.
        let mut clips: Vec<ClipMeta> =
            [5, 4, 3, 2, 1].into_iter().map(|id| ClipMeta { created_utc: id * DAY_MS, ..meta(id) }).collect();
        clips[1].fixed = true;
        let l = |max_clips, max_age_days| Limits { max_clips, max_age_days };
        assert_eq!(over_limits(&clips, l(0, 0), 10 * DAY_MS), 0);
        assert_eq!(over_limits(&clips, l(2, 0), 10 * DAY_MS), 3);
        assert_eq!(over_limits(&clips, l(5, 0), 10 * DAY_MS), 0);
        // Older than day 3.5: clips 3, 2, 1; 4 would be too, but it's fixed.
        assert_eq!(over_limits(&clips, l(0, 6), 10 * DAY_MS - DAY_MS / 2), 3);
        // Both: the union.
        assert_eq!(over_limits(&clips, l(3, 9), 12 * DAY_MS), 2);
    }
}
