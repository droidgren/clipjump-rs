//! Deciding what to do with a clipboard change (pure, no Win32).
//!
//! `clipboard.rs` reads the clipboard in two steps. First the cheap facts (the
//! `Header`: sequence number, owner, format list, "don't record" markers),
//! which `check_header` judges. Only if it passes is the payload read, and
//! `build` turns it into a `NewClip`. A password marked as excluded is
//! therefore never read at all.

use crate::model::{Hash, Kind, NewClip};

pub const CF_UNICODETEXT: u32 = 13;
pub const CF_LOCALE: u32 = 16;

/// How many characters of text a `ClipMeta` keeps for previews.
pub const PREVIEW_CHARS: usize = 300;

/// Clipboard owners whose changes are never recorded, by exe file name
/// (case-insensitive). The original Clipjump writes every clip it shows in
/// paste mode to the clipboard, so recording those would copy its history.
/// Becomes a setting in M4.
pub const DEFAULT_IGNORE_EXES: &[&str] = &["Clipjump.exe", "Clipjump_x64.exe"];

/// Facts about the clipboard that are cheap to read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    pub seq: u32,
    pub owner_pid: Option<u32>,
    /// File name only, such as `notepad.exe`.
    pub owner_exe: Option<String>,
    /// All formats on the clipboard, in clipboard order.
    pub formats: Vec<u32>,
    /// `ExcludeClipboardContentFromMonitorProcessing` or `Clipboard Viewer Ignore` is present.
    pub exclude_marker: bool,
    /// The DWORD in `CanIncludeInClipboardHistory`, if that format is present.
    pub can_include_in_history: Option<u32>,
}

/// What the reader knows about us.
#[derive(Debug, Clone, Copy)]
pub struct Ctx<'a> {
    /// The sequence number right after our own last write, or 0.
    pub own_seq: u32,
    pub our_pid: u32,
    /// The sequence number of the last change we handled, or 0.
    pub last_seq: u32,
    pub ignore_exes: &'a [&'a str],
}

/// Why a change wasn't recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    /// Already handled this sequence number.
    Unchanged,
    /// We put it there.
    OwnWrite,
    /// The source app asked clipboard tools not to record it (password managers).
    Excluded,
    IgnoredApp(String),
    /// The clipboard was emptied.
    Empty,
    /// No text. Images and files come in M3.
    Unsupported,
    /// A format is larger than the cap.
    TooBig,
    EmptyText,
    /// Identical to the newest clip.
    Duplicate,
}

pub fn check_header(h: &Header, ctx: &Ctx) -> Result<(), Skip> {
    if h.seq != 0 && h.seq == ctx.last_seq {
        return Err(Skip::Unchanged);
    }
    if (ctx.own_seq != 0 && h.seq == ctx.own_seq) || h.owner_pid == Some(ctx.our_pid) {
        return Err(Skip::OwnWrite);
    }
    if h.exclude_marker || h.can_include_in_history == Some(0) {
        return Err(Skip::Excluded);
    }
    if let Some(exe) = &h.owner_exe
        && ctx.ignore_exes.iter().any(|i| i.eq_ignore_ascii_case(exe))
    {
        return Err(Skip::IgnoredApp(exe.clone()));
    }
    if h.formats.is_empty() {
        return Err(Skip::Empty);
    }
    if !h.formats.contains(&CF_UNICODETEXT) {
        return Err(Skip::Unsupported);
    }
    Ok(())
}

/// The payload, read only after `check_header` passed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Body {
    /// CF_UNICODETEXT as stored, possibly with a NUL and garbage after the text.
    pub text_units: Vec<u16>,
    /// The size of the CF_UNICODETEXT block in bytes.
    pub text_bytes: usize,
    pub locale: Option<Vec<u8>>,
}

pub fn build(h: &Header, body: &Body, now_utc_ms: i64) -> Result<NewClip, Skip> {
    let end = body.text_units.iter().position(|&u| u == 0).unwrap_or(body.text_units.len());
    let text = String::from_utf16_lossy(&body.text_units[..end]);
    if text.is_empty() {
        return Err(Skip::EmptyText);
    }
    let mut formats = Vec::new();
    let mut size = body.text_bytes as u64;
    if let Some(l) = &body.locale {
        size += l.len() as u64;
        formats.push((format_name(CF_LOCALE), l.clone()));
    }
    Ok(NewClip {
        created_utc: now_utc_ms,
        kind: Kind::Text,
        size,
        preview: text.chars().take(PREVIEW_CHARS).collect(),
        hash: text_hash(&text),
        text: Some(text),
        formats,
        source_exe: h.owner_exe.clone(),
    })
}

/// The name a standard format is stored under.
pub fn format_name(id: u32) -> String {
    format!("CF_{id}")
}

/// The id of a standard format stored as `CF_<id>`.
pub fn standard_format_id(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("CF_")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|&id| id != 0)
}

/// The dedupe hash of a text clip. Locale is left out: the same text copied
/// from two apps is the same clip. M3 extends this to rich formats.
pub fn text_hash(text: &str) -> Hash {
    let mut h = Fnv128::new();
    h.write(b"text\0");
    h.write(text.as_bytes());
    h.finish()
}

/// FNV-1a, 128-bit. Not cryptographic; collisions only matter against the
/// newest clip, and at 128 bits they don't happen by accident.
struct Fnv128(u128);

impl Fnv128 {
    const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
    const PRIME: u128 = 0x0000000001000000000000000000013b;

    fn new() -> Fnv128 {
        Fnv128(Self::OFFSET)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u128;
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    fn finish(&self) -> Hash {
        self.0.to_be_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: u32 = 4242;
    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;
    const CF_DIBV5: u32 = 17;

    fn ctx() -> Ctx<'static> {
        Ctx { own_seq: 0, our_pid: ME, last_seq: 0, ignore_exes: DEFAULT_IGNORE_EXES }
    }

    fn header(formats: &[u32]) -> Header {
        Header {
            seq: 10,
            owner_pid: Some(1),
            owner_exe: Some("notepad.exe".into()),
            formats: formats.to_vec(),
            ..Default::default()
        }
    }

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    #[test]
    fn plain_text_passes() {
        assert_eq!(check_header(&header(&[CF_UNICODETEXT, CF_LOCALE]), &ctx()), Ok(()));
    }

    #[test]
    fn skips_in_priority_order() {
        let h = header(&[CF_UNICODETEXT]);
        assert_eq!(check_header(&h, &Ctx { last_seq: 10, ..ctx() }), Err(Skip::Unchanged));
        assert_eq!(check_header(&h, &Ctx { own_seq: 10, ..ctx() }), Err(Skip::OwnWrite));
        assert_eq!(check_header(&Header { owner_pid: Some(ME), ..h.clone() }, &ctx()), Err(Skip::OwnWrite));
        assert_eq!(check_header(&Header { exclude_marker: true, ..h.clone() }, &ctx()), Err(Skip::Excluded));
        assert_eq!(check_header(&Header { can_include_in_history: Some(0), ..h.clone() }, &ctx()), Err(Skip::Excluded));
        assert_eq!(check_header(&Header { can_include_in_history: Some(1), ..h.clone() }, &ctx()), Ok(()));
        assert_eq!(check_header(&header(&[]), &ctx()), Err(Skip::Empty));
        assert_eq!(check_header(&header(&[CF_DIB, CF_DIBV5]), &ctx()), Err(Skip::Unsupported));
        assert_eq!(check_header(&header(&[CF_HDROP]), &ctx()), Err(Skip::Unsupported));
    }

    #[test]
    fn own_seq_zero_means_none() {
        let h = Header { seq: 0, ..header(&[CF_UNICODETEXT]) };
        assert_eq!(check_header(&h, &ctx()), Ok(()));
    }

    #[test]
    fn ignored_apps_case_insensitive() {
        let h = Header { owner_exe: Some("CLIPJUMP_X64.EXE".into()), ..header(&[CF_UNICODETEXT]) };
        assert_eq!(check_header(&h, &ctx()), Err(Skip::IgnoredApp("CLIPJUMP_X64.EXE".into())));
        let h = Header { owner_exe: Some("clipjump-rs.exe".into()), ..header(&[CF_UNICODETEXT]) };
        assert_eq!(check_header(&h, &ctx()), Ok(()));
    }

    #[test]
    fn build_cuts_at_nul_and_keeps_locale() {
        let mut u = units("h\u{e9}llo");
        u.extend([0x41, 0x42]); // garbage after the NUL
        let body = Body { text_bytes: u.len() * 2, text_units: u, locale: Some(vec![0x1d, 0x04, 0, 0]) };
        let c = build(&header(&[CF_UNICODETEXT, CF_LOCALE]), &body, 77).unwrap();
        assert_eq!(c.text.as_deref(), Some("h\u{e9}llo"));
        assert_eq!(c.preview, "h\u{e9}llo");
        assert_eq!(c.kind, Kind::Text);
        assert_eq!(c.created_utc, 77);
        assert_eq!(c.size, 16 + 4);
        assert_eq!(c.formats, vec![("CF_16".to_string(), vec![0x1d, 0x04, 0, 0])]);
        assert_eq!(c.source_exe.as_deref(), Some("notepad.exe"));
        assert_eq!(c.hash, text_hash("h\u{e9}llo"));
    }

    #[test]
    fn build_without_nul_and_lone_surrogate() {
        let body = Body { text_units: vec![0x61, 0xD800, 0x62], text_bytes: 6, locale: None };
        let c = build(&header(&[CF_UNICODETEXT]), &body, 0).unwrap();
        assert_eq!(c.text.as_deref(), Some("a\u{FFFD}b"));
        assert!(c.formats.is_empty());
    }

    #[test]
    fn empty_text_is_skipped() {
        let body = Body { text_units: vec![0, 0x41], text_bytes: 4, locale: None };
        assert_eq!(build(&header(&[CF_UNICODETEXT]), &body, 0), Err(Skip::EmptyText));
    }

    #[test]
    fn preview_is_limited_in_chars() {
        let long: String = "\u{1F600}".repeat(PREVIEW_CHARS + 5);
        let u = units(&long);
        let body = Body { text_bytes: u.len() * 2, text_units: u, locale: None };
        let c = build(&header(&[CF_UNICODETEXT]), &body, 0).unwrap();
        assert_eq!(c.preview.chars().count(), PREVIEW_CHARS);
        assert_eq!(c.text.unwrap().chars().count(), PREVIEW_CHARS + 5);
    }

    #[test]
    fn standard_format_names_round_trip() {
        assert_eq!(standard_format_id(&format_name(CF_LOCALE)), Some(CF_LOCALE));
        assert_eq!(standard_format_id("CF_13"), Some(13));
        for bad in ["CF_", "CF_0", "CF_x1", "CF_+1", "CF_99999999999", "HTML Format", "cf_13", ""] {
            assert_eq!(standard_format_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn hash_known_values_and_sensitivity() {
        // FNV-1a 128 of the empty input is the offset basis.
        assert_eq!(Fnv128::new().finish(), 0x6c62272e07bb014262b821756295c58du128.to_be_bytes());
        // Published test vector: FNV-1a 128 of "a".
        let mut h = Fnv128::new();
        h.write(b"a");
        assert_eq!(h.finish(), 0xd228cb696f1a8caf78912b704e4a8964u128.to_be_bytes());
        assert_eq!(text_hash("abc"), text_hash("abc"));
        assert_ne!(text_hash("abc"), text_hash("abd"));
        assert_ne!(text_hash("abc"), text_hash("abc "));
    }
}
