//! Deciding what to do with a clipboard change (pure, no Win32).
//!
//! `clipboard.rs` reads the clipboard in two steps. First the cheap facts (the
//! `Header`: sequence number, owner, format list, "don't record" markers),
//! which `check_header` judges. Only if it passes is the payload read, and
//! `build` turns it into a `NewClip`. A password marked as excluded is
//! therefore never read at all.
//!
//! **Kinds** (PLAN.md §3, M3). Files (CF_HDROP) come first: Explorer offers
//! nothing else worth keeping. Then text, kept with its `HTML Format` and
//! `Rich Text Format` so formatting survives. Those are kept in the order the
//! source app offered them, because programs such as Word pick the first one
//! they know, and the duplicate check ignores them (see `text_hash`). An image is recorded when there
//! is no text, or only blank text (Word adds a placeholder character to a
//! copied picture). Text with an image next to it, such as cells from Excel,
//! stays a text clip and the image is not read: Excel draws it only when asked,
//! which can take seconds.

use crate::model::{Hash, Kind, NewClip, NewHistory};
use crate::store::Payload;
use crate::strings;

pub const CF_DIB: u32 = 8;
pub const CF_UNICODETEXT: u32 = 13;
pub const CF_HDROP: u32 = 15;
pub const CF_LOCALE: u32 = 16;
pub const CF_DIBV5: u32 = 17;

/// Registered formats, by name.
pub const FMT_PNG: &str = "PNG";
pub const FMT_HTML: &str = "HTML Format";
pub const FMT_RTF: &str = "Rich Text Format";
pub const FMT_DROP_EFFECT: &str = "Preferred DropEffect";

/// `Preferred DropEffect` for copying files.
pub const DROPEFFECT_COPY: u32 = 1;

/// How many characters of text a `ClipMeta` keeps for previews.
pub const PREVIEW_CHARS: usize = 300;

/// This session's ids of the registered formats we look for; 0 = unknown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Registered {
    pub png: u32,
    pub html: u32,
    pub rtf: u32,
}

/// Facts about the clipboard that are cheap to read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    pub seq: u32,
    pub owner_pid: Option<u32>,
    /// File name only, such as `notepad.exe`.
    pub owner_exe: Option<String>,
    /// The window in front when the change was read: its program's exe file
    /// name and its window class (the ignore list, PLAN.md §1.11).
    pub window_exe: Option<String>,
    pub window_class: Option<String>,
    /// The title of the window in front, read only when `sensitive_titles`
    /// has entries. Never logged: it may hold private text.
    pub window_title: Option<String>,
    /// The window in front has an owner window, as a browser's extension
    /// popup does. Read only with `sensitive_browser_popups`.
    pub window_owned: bool,
    /// All formats on the clipboard, in clipboard order.
    pub formats: Vec<u32>,
    /// `ExcludeClipboardContentFromMonitorProcessing` or `Clipboard Viewer Ignore` is present.
    pub exclude_marker: bool,
    /// The DWORD in `CanIncludeInClipboardHistory`, if that format is present.
    pub can_include_in_history: Option<u32>,
    pub reg: Registered,
    /// The clipboard owner or the window in front is on `sensitive_apps`, or
    /// the window in front has a title from `sensitive_titles` or is a
    /// browser popup (`sensitive_browser_popups`).
    pub sensitive: bool,
}

/// What the reader knows about us.
#[derive(Debug, Clone, Copy)]
pub struct Ctx<'a> {
    /// The sequence number right after our own last write, or 0.
    pub own_seq: u32,
    pub our_pid: u32,
    /// The sequence number of the last change we handled, or 0.
    pub last_seq: u32,
    /// Copies their program marks as private aren't recorded: the
    /// `skip_private` setting.
    pub skip_private: bool,
    /// Programs whose copies are never recorded, by exe file name
    /// (case-insensitive): the `ignore_apps` setting. Matched against the
    /// clipboard owner and the window in front.
    pub ignore_exes: &'a [String],
    /// Window classes in front of which copies aren't recorded
    /// (case-insensitive): the `ignore_classes` setting.
    pub ignore_classes: &'a [String],
    /// Programs whose copies are kept only briefly and never go into the
    /// history (case-insensitive): the `sensitive_apps` setting. Matched as
    /// `ignore_exes` is.
    pub sensitive_exes: &'a [String],
    /// Parts of window titles: a copy made while the window in front has a
    /// title containing one (case-insensitive) is handled as one from
    /// `sensitive_exes`. The `sensitive_titles` setting.
    pub sensitive_titles: &'a [String],
    /// Copies made in a browser's extension popup are handled as ones from
    /// `sensitive_exes`: the `sensitive_browser_popups` setting.
    pub sensitive_browser_popups: bool,
}

/// Chromium-based browsers, by exe file name, whose extension popups
/// `sensitive_browser_popups` covers.
pub const BROWSERS: &[&str] = &["chrome.exe", "msedge.exe", "brave.exe", "vivaldi.exe", "opera.exe"];

/// The window class of every Chromium window.
const CHROMIUM_CLASS: &str = "Chrome_WidgetWin_1";

/// Whether the window in front is a Chromium browser's extension popup, such
/// as Bitwarden's toolbar popup: a browser window without a title that has an
/// owner (the browser window). Browser windows and pop-out windows have
/// titles.
pub fn is_browser_popup(h: &Header) -> bool {
    h.window_owned
        && h.window_title.as_deref().is_none_or(str::is_empty)
        && h.window_class.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(CHROMIUM_CLASS))
        && h.window_exe.as_deref().is_some_and(|e| BROWSERS.iter().any(|b| b.eq_ignore_ascii_case(e)))
}

/// Whether the copy was made in a program on `sensitive_apps` (the clipboard
/// owner or the window in front), while the window in front had a title from
/// `sensitive_titles`, or in a browser popup with `sensitive_browser_popups`.
pub fn is_sensitive(h: &Header, ctx: &Ctx) -> bool {
    let app = || {
        h.owner_exe
            .iter()
            .chain(&h.window_exe)
            .any(|exe| ctx.sensitive_exes.iter().any(|s| s.eq_ignore_ascii_case(exe)))
    };
    let title = || {
        h.window_title.as_deref().is_some_and(|t| {
            let t = t.to_lowercase();
            // An empty entry would match every window; the settings refuse one.
            ctx.sensitive_titles.iter().any(|s| !s.is_empty() && t.contains(&s.to_lowercase()))
        })
    };
    app() || title() || (ctx.sensitive_browser_popups && is_browser_popup(h))
}

/// Why a text copy isn't recorded (`never_record`, `skip_card_numbers`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeverRecord {
    /// It matches the `never_record` pattern with this index (from 1, as the
    /// log and the messages count).
    Pattern(usize),
    CardNumber,
}

/// Whether a copy with this text is never recorded. The log may name the
/// result, never the text.
pub fn never_record(text: &str, patterns: &[regex_lite::Regex], cards: bool) -> Option<NeverRecord> {
    if let Some(i) = patterns.iter().position(|p| p.is_match(text)) {
        return Some(NeverRecord::Pattern(i + 1));
    }
    (cards && is_card_number(text)).then_some(NeverRecord::CardNumber)
}

/// A copy that is only a payment card number: trimmed, 13 to 19 digits, in
/// groups split by single spaces or dashes, passing the Luhn check. Numbers
/// inside a longer text don't count, so order numbers there aren't lost.
pub fn is_card_number(text: &str) -> bool {
    let t = text.trim();
    let mut digits = Vec::with_capacity(19);
    let mut last_sep = true;
    for c in t.chars() {
        match c {
            '0'..='9' => {
                digits.push(c as u32 - '0' as u32);
                last_sep = false;
            }
            ' ' | '-' if !last_sep => last_sep = true,
            _ => return false,
        }
        if digits.len() > 19 {
            return false;
        }
    }
    if last_sep || !(13..=19).contains(&digits.len()) {
        return false;
    }
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| if i % 2 == 1 { if d * 2 > 9 { d * 2 - 9 } else { d * 2 } } else { d })
        .sum();
    sum.is_multiple_of(10)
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
    /// The window in front has a window class on the ignore list.
    IgnoredWindow(String),
    /// The clipboard was emptied.
    Empty,
    /// No text, files or image.
    Unsupported,
    /// The main format is larger than the cap.
    TooBig,
    EmptyText,
    /// The file list or image couldn't be read.
    Unreadable,
    /// Identical to the newest clip.
    Duplicate,
}

/// The main formats on offer, as `check_header` found them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    pub files: bool,
    pub text: bool,
    /// The image format to read, if any: PNG (keeps transparency), else CF_DIB.
    pub image: Option<u32>,
}

pub fn check_header(h: &Header, ctx: &Ctx) -> Result<Wanted, Skip> {
    if h.seq != 0 && h.seq == ctx.last_seq {
        return Err(Skip::Unchanged);
    }
    if (ctx.own_seq != 0 && h.seq == ctx.own_seq) || h.owner_pid == Some(ctx.our_pid) {
        return Err(Skip::OwnWrite);
    }
    if ctx.skip_private && (h.exclude_marker || h.can_include_in_history == Some(0)) {
        return Err(Skip::Excluded);
    }
    let ignored = |exe: &String| ctx.ignore_exes.iter().any(|i| i.eq_ignore_ascii_case(exe));
    if let Some(exe) = h.owner_exe.iter().chain(&h.window_exe).find(|e| ignored(e)) {
        return Err(Skip::IgnoredApp(exe.clone()));
    }
    if let Some(class) = &h.window_class
        && ctx.ignore_classes.iter().any(|c| c.eq_ignore_ascii_case(class))
    {
        return Err(Skip::IgnoredWindow(class.clone()));
    }
    if h.formats.is_empty() {
        return Err(Skip::Empty);
    }
    let has = |f: u32| f != 0 && h.formats.contains(&f);
    // Windows offers CF_DIB for any bitmap (it converts CF_BITMAP and
    // CF_DIBV5), and decodes it more reliably than CF_DIBV5.
    let image = [h.reg.png, CF_DIB, CF_DIBV5].into_iter().find(|&f| has(f));
    let w = Wanted { files: has(CF_HDROP), text: has(CF_UNICODETEXT), image };
    if !w.files && !w.text && w.image.is_none() {
        return Err(Skip::Unsupported);
    }
    Ok(w)
}

/// The payload, read only after `check_header` passed. Images are decoded
/// separately (WIC) and go through `build_image`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    Text(TextBody),
    /// CF_HDROP as stored.
    Files(Vec<u8>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextBody {
    /// CF_UNICODETEXT as stored, possibly with a NUL and garbage after the text.
    pub units: Vec<u16>,
    /// The size of the CF_UNICODETEXT block in bytes.
    pub bytes: usize,
    pub locale: Option<Vec<u8>>,
    pub html: Option<Vec<u8>>,
    pub rtf: Option<Vec<u8>>,
}

/// The text up to its first NUL.
pub fn text_units(units: &[u16]) -> &[u16] {
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    &units[..end]
}

/// True if the text has nothing visible: only white space and U+FFFC, the
/// placeholder Word puts in the text of a copied picture.
pub fn is_blank(units: &[u16]) -> bool {
    char::decode_utf16(text_units(units).iter().copied()).all(|c| c.is_ok_and(|c| c.is_whitespace() || c == '\u{FFFC}'))
}

pub fn build(h: &Header, body: Body, now_utc_ms: i64) -> Result<NewClip, Skip> {
    match body {
        Body::Text(t) => build_text(h, t, now_utc_ms),
        Body::Files(hdrop) => build_files(h, hdrop, now_utc_ms),
    }
}

fn build_text(h: &Header, t: TextBody, now_utc_ms: i64) -> Result<NewClip, Skip> {
    let text = String::from_utf16_lossy(text_units(&t.units));
    if text.is_empty() {
        return Err(Skip::EmptyText);
    }
    // Rich formats first, in the order the source app offered them: programs
    // that take the first format they know then get the one it meant.
    let pos = |id: u32| h.formats.iter().position(|&f| f != 0 && f == id).unwrap_or(usize::MAX);
    let mut rich = [(pos(h.reg.html), FMT_HTML, t.html), (pos(h.reg.rtf), FMT_RTF, t.rtf)];
    rich.sort_by_key(|r| r.0);
    let mut formats = Vec::new();
    for (_, name, data) in rich {
        if let Some(d) = data.filter(|d| !d.is_empty()) {
            formats.push((name.to_string(), d));
        }
    }
    let hash = text_hash(&text);
    if let Some(l) = t.locale {
        formats.push((format_name(CF_LOCALE), l));
    }
    let size = t.bytes as u64 + formats.iter().map(|(_, d)| d.len() as u64).sum::<u64>();
    Ok(NewClip {
        created_utc: now_utc_ms,
        kind: Kind::Text,
        size,
        preview: text.chars().take(PREVIEW_CHARS).collect(),
        hash,
        text: Some(text),
        formats,
        thumb: None,
        source_exe: h.owner_exe.clone(),
        sensitive: h.sensitive,
    })
}

fn build_files(h: &Header, hdrop: Vec<u8>, now_utc_ms: i64) -> Result<NewClip, Skip> {
    let paths = parse_hdrop(&hdrop).ok_or(Skip::Unreadable)?;
    let preview: String = strings::files_preview(&paths).chars().take(PREVIEW_CHARS).collect();
    Ok(NewClip {
        created_utc: now_utc_ms,
        kind: Kind::Files,
        size: hdrop.len() as u64,
        preview,
        text: None,
        hash: files_hash(&paths),
        // A pasted clip always copies, even if the files were cut: by the
        // time an older clip is pasted, a move could surprise (decision 14).
        formats: vec![
            (format_name(CF_HDROP), hdrop),
            (FMT_DROP_EFFECT.to_string(), DROPEFFECT_COPY.to_le_bytes().to_vec()),
        ],
        thumb: None,
        source_exe: h.owner_exe.clone(),
        sensitive: h.sensitive,
    })
}

/// A text clip made from `text` alone, without formatting (an edited clip).
pub fn text_clip(text: &str, now_utc_ms: i64) -> NewClip {
    NewClip {
        created_utc: now_utc_ms,
        kind: Kind::Text,
        size: (text.encode_utf16().count() as u64 + 1) * 2,
        preview: text.chars().take(PREVIEW_CHARS).collect(),
        hash: text_hash(text),
        text: Some(text.to_string()),
        formats: Vec::new(),
        thumb: None,
        source_exe: None,
        sensitive: false,
    }
}

/// Why a file's bytes aren't text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotText {
    /// It has NUL bytes, as binary files do (and UTF-16 without a BOM).
    Binary,
    /// Not UTF-8 and without a BOM: the caller tries the ANSI code page.
    Unknown,
}

/// The text of a text file: UTF-8 (with or without a BOM) or UTF-16 with a
/// BOM. Line ends are kept as they are.
pub fn file_text(bytes: &[u8]) -> Result<String, NotText> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(rest.to_vec()).map_err(|_| NotText::Unknown).and_then(no_nul);
    }
    let utf16 = |rest: &[u8], le: bool| {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| if le { u16::from_le_bytes(c) } else { u16::from_be_bytes(c) })
            .collect();
        String::from_utf16(&units).map_err(|_| NotText::Binary).and_then(no_nul)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, false);
    }
    if bytes.contains(&0) {
        return Err(NotText::Binary);
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| NotText::Unknown)
}

fn no_nul(s: String) -> Result<String, NotText> {
    if s.contains('\0') { Err(NotText::Binary) } else { Ok(s) }
}

/// File extensions that Copy file data reads as an image (WIC decodes them).
pub const IMAGE_EXTENSIONS: [&str; 9] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "ico", "jxr"];

/// True if `path` ends with one of `IMAGE_EXTENSIONS`.
pub fn is_image_file(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').is_some_and(|(_, ext)| IMAGE_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

/// A decoded clipboard image, ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageClip {
    pub width: u32,
    pub height: u32,
    /// `image_hash` of the pixels.
    pub hash: Hash,
    pub png: Vec<u8>,
    /// A smaller PNG for previews, if the image is large.
    pub thumb: Option<Vec<u8>>,
    /// Bytes of the clipboard format it was read from.
    pub source_bytes: u64,
}

pub fn build_image(h: &Header, img: ImageClip, now_utc_ms: i64) -> NewClip {
    NewClip {
        created_utc: now_utc_ms,
        kind: Kind::Image,
        size: img.source_bytes,
        preview: strings::image_preview(img.width, img.height),
        text: None,
        hash: img.hash,
        formats: vec![(FMT_PNG.to_string(), img.png)],
        thumb: img.thumb,
        source_exe: h.owner_exe.clone(),
        sensitive: h.sensitive,
    }
}

/// The paths in a CF_HDROP (a `DROPFILES` header, then NUL-separated paths
/// ending with an empty one). None if malformed or empty.
pub fn parse_hdrop(data: &[u8]) -> Option<Vec<String>> {
    let u32_at = |i: usize| data.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let start = u32_at(0)? as usize;
    let wide = u32_at(16)? != 0;
    let list = data.get(start..)?;
    let paths: Vec<String> = if wide {
        let units: Vec<u16> = list.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
        units.split(|&u| u == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy).collect()
    } else {
        // ANSI: only for the preview and the hash; the bytes are pasted as stored.
        list.split(|&b| b == 0).take_while(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect()
    };
    (!paths.is_empty()).then_some(paths)
}

/// What the history keeps of `clip` (PLAN.md §1.6): text without its
/// formatting; a file list as its CF_HDROP, with the paths as its text (for
/// searching); an image only with `store_images`, as its preview picture
/// (the thumbnail, or the PNG of an image small enough to have none). None
/// for anything else.
pub fn history_entry(clip: &NewClip, store_images: bool) -> Option<NewHistory> {
    let format = |name: &str| clip.formats.iter().find(|(n, _)| n == name).map(|(_, d)| d.clone());
    let (text, data) = match clip.kind {
        Kind::Text => (Some(clip.text.clone()?), None),
        Kind::Files => {
            let hdrop = format(&format_name(CF_HDROP))?;
            let paths = parse_hdrop(&hdrop)?;
            (Some(paths.join("\r\n")), Some(hdrop))
        }
        Kind::Image if store_images => (None, Some(clip.thumb.clone().or_else(|| format(FMT_PNG))?)),
        Kind::Image | Kind::Other => return None,
    };
    Some(NewHistory {
        created_utc: clip.created_utc,
        kind: clip.kind,
        preview: clip.preview.clone(),
        text,
        data,
        source_exe: clip.source_exe.clone(),
    })
}

/// A history entry as clipboard data: plain text, a file list to copy, or
/// an image.
pub fn history_payload(kind: Kind, text: Option<String>, data: Option<Vec<u8>>) -> Payload {
    match (kind, data) {
        (Kind::Files, Some(hdrop)) => Payload {
            text: None,
            formats: vec![
                (format_name(CF_HDROP), hdrop),
                (FMT_DROP_EFFECT.to_string(), DROPEFFECT_COPY.to_le_bytes().to_vec()),
            ],
        },
        (Kind::Image, Some(png)) => Payload { text: None, formats: vec![(FMT_PNG.to_string(), png)] },
        _ => Payload { text, formats: Vec::new() },
    }
}

/// What E in paste mode writes to a file, and the file's extension: text as
/// UTF-8, an image as its PNG, a file list as one path per line. None for a
/// clip with none of these.
pub fn export_bytes(kind: Kind, p: &Payload) -> Option<(&'static str, Vec<u8>)> {
    let format = |name: &str| p.formats.iter().find(|(n, _)| n == name).map(|(_, d)| d);
    match kind {
        Kind::Text => p.text.as_ref().map(|t| ("txt", t.clone().into_bytes())),
        Kind::Image => format(FMT_PNG).map(|png| ("png", png.clone())),
        Kind::Files => {
            let paths = parse_hdrop(format(&format_name(CF_HDROP))?)?;
            Some(("txt", paths.iter().map(|p| format!("{p}\r\n")).collect::<String>().into_bytes()))
        }
        Kind::Other => None,
    }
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

/// The dedupe hash of a text clip: the text alone. Locale and formatting are
/// left out: Word's HTML differs on every copy, even of unchanged text, so
/// comparing it would record each copy again. When the same text arrives with
/// other formatting, the worker updates the newest clip's formats instead
/// (PLAN.md decision 14).
pub fn text_hash(text: &str) -> Hash {
    let mut h = Fnv128::new();
    h.write(b"text\0");
    h.write(text.as_bytes());
    h.finish()
}

pub fn files_hash(paths: &[String]) -> Hash {
    let mut h = Fnv128::new();
    h.write(b"files");
    for p in paths {
        h.write(b"\0");
        h.write(p.as_bytes());
    }
    h.finish()
}

/// The dedupe hash of an image: its pixels, so the same picture is the same
/// clip whether it arrived as PNG or as a bitmap.
pub fn image_hash(width: u32, height: u32, bgra: &[u8]) -> Hash {
    let mut h = Fnv128::new();
    h.write(b"image\0");
    h.write(&width.to_le_bytes());
    h.write(&height.to_le_bytes());
    h.write(bgra);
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
pub(crate) mod tests {
    use super::*;

    const ME: u32 = 4242;
    const PNG_ID: u32 = 0xC123;
    const HTML_ID: u32 = 0xC124;

    /// The default `ignore_apps`.
    pub fn default_ignore() -> &'static [String] {
        static V: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        V.get_or_init(|| crate::settings::Settings::default().ignore_apps)
    }

    fn ctx() -> Ctx<'static> {
        Ctx {
            own_seq: 0,
            our_pid: ME,
            last_seq: 0,
            skip_private: true,
            ignore_exes: default_ignore(),
            ignore_classes: &[],
            sensitive_exes: &[],
            sensitive_titles: &[],
            sensitive_browser_popups: false,
        }
    }

    fn header(formats: &[u32]) -> Header {
        Header {
            seq: 10,
            owner_pid: Some(1),
            owner_exe: Some("notepad.exe".into()),
            formats: formats.to_vec(),
            reg: Registered { png: PNG_ID, html: HTML_ID, rtf: 0xC125 },
            ..Default::default()
        }
    }

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn text_body(s: &str) -> TextBody {
        let u = units(s);
        TextBody { bytes: u.len() * 2, units: u, ..Default::default() }
    }

    /// A DROPFILES block with wide paths.
    pub(crate) fn hdrop(paths: &[&str]) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&20u32.to_le_bytes());
        d.extend_from_slice(&[0; 12]); // pt, fNC
        d.extend_from_slice(&1u32.to_le_bytes()); // fWide
        for p in paths {
            d.extend(p.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        d.extend_from_slice(&[0, 0]);
        d
    }

    #[test]
    fn plain_text_passes() {
        let w = check_header(&header(&[CF_UNICODETEXT, CF_LOCALE]), &ctx()).unwrap();
        assert_eq!(w, Wanted { files: false, text: true, image: None });
    }

    #[test]
    fn skips_in_priority_order() {
        let h = header(&[CF_UNICODETEXT]);
        assert_eq!(check_header(&h, &Ctx { last_seq: 10, ..ctx() }), Err(Skip::Unchanged));
        assert_eq!(check_header(&h, &Ctx { own_seq: 10, ..ctx() }), Err(Skip::OwnWrite));
        assert_eq!(check_header(&Header { owner_pid: Some(ME), ..h.clone() }, &ctx()), Err(Skip::OwnWrite));
        assert_eq!(check_header(&Header { exclude_marker: true, ..h.clone() }, &ctx()), Err(Skip::Excluded));
        assert_eq!(check_header(&Header { can_include_in_history: Some(0), ..h.clone() }, &ctx()), Err(Skip::Excluded));
        assert!(check_header(&Header { can_include_in_history: Some(1), ..h.clone() }, &ctx()).is_ok());
        assert_eq!(check_header(&header(&[]), &ctx()), Err(Skip::Empty));
        assert_eq!(check_header(&header(&[HTML_ID, 0xC200]), &ctx()), Err(Skip::Unsupported));
        // An excluded image is never read either.
        assert_eq!(check_header(&Header { exclude_marker: true, ..header(&[CF_DIB]) }, &ctx()), Err(Skip::Excluded));
        // skip_private off: a copy marked private is recorded like any other.
        let all = Ctx { skip_private: false, ..ctx() };
        let text = Wanted { files: false, text: true, image: None };
        assert_eq!(check_header(&Header { exclude_marker: true, ..h.clone() }, &all), Ok(text));
        assert_eq!(check_header(&Header { can_include_in_history: Some(0), ..h.clone() }, &all), Ok(text));
        assert!(check_header(&Header { exclude_marker: true, ..header(&[CF_DIB]) }, &all).unwrap().image.is_some());
        // The other checks still apply.
        assert_eq!(
            check_header(&Header { exclude_marker: true, ..h.clone() }, &Ctx { own_seq: 10, ..all }),
            Err(Skip::OwnWrite)
        );
    }

    #[test]
    fn files_images_and_mixtures() {
        let w = |f: &[u32]| check_header(&header(f), &ctx()).unwrap();
        assert_eq!(w(&[CF_HDROP]), Wanted { files: true, text: false, image: None });
        assert_eq!(w(&[CF_DIB, CF_DIBV5]).image, Some(CF_DIB));
        assert_eq!(w(&[CF_DIBV5]).image, Some(CF_DIBV5));
        assert_eq!(w(&[CF_DIB, PNG_ID, CF_DIBV5]).image, Some(PNG_ID));
        let excel = w(&[CF_UNICODETEXT, HTML_ID, CF_DIB]);
        assert!(excel.text && excel.image == Some(CF_DIB));
        // An unknown PNG id (0) never matches a format.
        let h = Header { reg: Registered::default(), ..header(&[0xC123]) };
        assert_eq!(check_header(&h, &ctx()), Err(Skip::Unsupported));
    }

    #[test]
    fn own_seq_zero_means_none() {
        let h = Header { seq: 0, ..header(&[CF_UNICODETEXT]) };
        assert!(check_header(&h, &ctx()).is_ok());
    }

    #[test]
    fn ignored_apps_case_insensitive() {
        let h = Header { owner_exe: Some("CLIPJUMP_X64.EXE".into()), ..header(&[CF_UNICODETEXT]) };
        assert_eq!(check_header(&h, &ctx()), Err(Skip::IgnoredApp("CLIPJUMP_X64.EXE".into())));
        let h = Header { owner_exe: Some("clipjump-rs.exe".into()), ..header(&[CF_UNICODETEXT]) };
        assert!(check_header(&h, &ctx()).is_ok());
    }

    #[test]
    fn ignored_window_in_front() {
        let classes = ["Notepad".to_string()];
        let apps = ["keepass.exe".to_string()];
        let c = Ctx { ignore_exes: &apps, ignore_classes: &classes, ..ctx() };
        // The program in front, though another one owns the clipboard.
        let h = Header { window_exe: Some("KeePass.exe".into()), ..header(&[CF_UNICODETEXT]) };
        assert_eq!(check_header(&h, &c), Err(Skip::IgnoredApp("KeePass.exe".into())));
        let h = Header { window_class: Some("notepad".into()), ..header(&[CF_UNICODETEXT]) };
        assert_eq!(check_header(&h, &c), Err(Skip::IgnoredWindow("notepad".into())));
        let h = Header { window_class: Some("Notepad++".into()), ..header(&[CF_UNICODETEXT]) };
        assert!(check_header(&h, &c).is_ok());
    }

    #[test]
    fn text_clip_and_file_text() {
        let c = text_clip("a\r\nb", 5);
        assert_eq!((c.kind, c.size, c.preview.as_str(), c.created_utc), (Kind::Text, 10, "a\r\nb", 5));
        assert_eq!(c.hash, text_hash("a\r\nb"));
        assert!(c.formats.is_empty());

        assert_eq!(file_text(b"plain \xc3\xa9"), Ok("plain \u{e9}".into()));
        assert_eq!(file_text(b"\xEF\xBB\xBFbom"), Ok("bom".into()));
        assert_eq!(file_text(&[0xFF, 0xFE, b'h', 0, b'i', 0]), Ok("hi".into()));
        assert_eq!(file_text(&[0xFE, 0xFF, 0, b'h', 0, b'i']), Ok("hi".into()));
        assert_eq!(file_text(b"bin\0ary"), Err(NotText::Binary));
        assert_eq!(file_text(b"caf\xe9"), Err(NotText::Unknown));
        assert_eq!(file_text(b""), Ok(String::new()));

        assert!(is_image_file("C:\\x\\Photo.JPG"));
        assert!(is_image_file("a.png"));
        assert!(!is_image_file("C:\\x.png\\notes.txt"));
        assert!(!is_image_file("C:\\png"));
    }

    #[test]
    fn build_cuts_at_nul_and_keeps_locale() {
        let mut u = units("h\u{e9}llo");
        u.extend([0x41, 0x42]); // garbage after the NUL
        let body =
            TextBody { bytes: u.len() * 2, units: u, locale: Some(vec![0x1d, 0x04, 0, 0]), ..Default::default() };
        let c = build(&header(&[CF_UNICODETEXT, CF_LOCALE]), Body::Text(body), 77).unwrap();
        assert_eq!(c.text.as_deref(), Some("h\u{e9}llo"));
        assert_eq!(c.preview, "h\u{e9}llo");
        assert_eq!(c.kind, Kind::Text);
        assert_eq!(c.created_utc, 77);
        assert_eq!(c.size, 16 + 4);
        assert_eq!(c.formats, vec![("CF_16".to_string(), vec![0x1d, 0x04, 0, 0])]);
        assert_eq!(c.source_exe.as_deref(), Some("notepad.exe"));
        assert_eq!(c.hash, text_hash("h\u{e9}llo"));
        assert_eq!(c.thumb, None);
    }

    #[test]
    fn rich_text_keeps_html_and_rtf_in_source_order() {
        let body = || TextBody {
            html: Some(b"<b>hi</b>".to_vec()),
            rtf: Some(b"{\\rtf1 \\b hi}".to_vec()),
            locale: Some(vec![9, 4, 0, 0]),
            ..text_body("hi")
        };
        let names = |c: &NewClip| c.formats.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        // Word offers RTF before HTML; other programs the other way round.
        let word = build(&header(&[0xC125, HTML_ID, CF_UNICODETEXT]), Body::Text(body()), 0).unwrap();
        assert_eq!(names(&word), [FMT_RTF, FMT_HTML, "CF_16"]);
        let other = build(&header(&[HTML_ID, CF_UNICODETEXT, 0xC125]), Body::Text(body()), 0).unwrap();
        assert_eq!(names(&other), [FMT_HTML, FMT_RTF, "CF_16"]);
        assert_eq!(word.size, 6 + 9 + 13 + 4);
        // Formatting doesn't count in the duplicate check.
        assert_eq!(word.hash, text_hash("hi"));
        // An empty rich format is dropped.
        let empty = TextBody { html: Some(Vec::new()), ..text_body("hi") };
        assert!(build(&header(&[]), Body::Text(empty), 0).unwrap().formats.is_empty());
    }

    #[test]
    fn build_without_nul_and_lone_surrogate() {
        let body = TextBody { units: vec![0x61, 0xD800, 0x62], bytes: 6, ..Default::default() };
        let c = build(&header(&[CF_UNICODETEXT]), Body::Text(body), 0).unwrap();
        assert_eq!(c.text.as_deref(), Some("a\u{FFFD}b"));
        assert!(c.formats.is_empty());
    }

    #[test]
    fn empty_text_is_skipped() {
        let body = TextBody { units: vec![0, 0x41], bytes: 4, ..Default::default() };
        assert_eq!(build(&header(&[CF_UNICODETEXT]), Body::Text(body), 0), Err(Skip::EmptyText));
    }

    #[test]
    fn blank_text() {
        assert!(is_blank(&units("")));
        assert!(is_blank(&units(" \r\n\t\u{FFFC}")));
        assert!(!is_blank(&units(" x ")));
        assert!(!is_blank(&[0xD800])); // a lone surrogate isn't nothing
        let mut u = units(" ");
        u.extend(units("hidden after the NUL"));
        assert!(is_blank(&u));
    }

    #[test]
    fn preview_is_limited_in_chars() {
        let long: String = "\u{1F600}".repeat(PREVIEW_CHARS + 5);
        let c = build(&header(&[CF_UNICODETEXT]), Body::Text(text_body(&long)), 0).unwrap();
        assert_eq!(c.preview.chars().count(), PREVIEW_CHARS);
        assert_eq!(c.text.unwrap().chars().count(), PREVIEW_CHARS + 5);
    }

    #[test]
    fn hdrop_parsing() {
        let d = hdrop(&[r"C:\a\one.txt", r"C:\a\tw\u{f6}.txt"]);
        assert_eq!(parse_hdrop(&d).unwrap(), [r"C:\a\one.txt", r"C:\a\tw\u{f6}.txt"]);
        // ANSI paths.
        let mut a = d[..20].to_vec();
        a[16] = 0;
        a.extend_from_slice(b"C:\\x.bin\0D:\\y\0\0");
        assert_eq!(parse_hdrop(&a).unwrap(), [r"C:\x.bin", r"D:\y"]);
        // Malformed or empty.
        assert_eq!(parse_hdrop(&d[..10]), None);
        assert_eq!(parse_hdrop(&hdrop(&[])), None);
        let mut far = d.clone();
        far[0] = 200;
        assert_eq!(parse_hdrop(&far), None);
        // No terminator: the paths that are there still count.
        assert_eq!(parse_hdrop(&d[..d.len() - 2]).unwrap().len(), 2);
    }

    #[test]
    fn files_clip_copies_and_previews_names() {
        let d = hdrop(&[r"C:\docs\a.txt", r"C:\docs\b.txt"]);
        let c = build(&header(&[CF_HDROP]), Body::Files(d.clone()), 5).unwrap();
        assert_eq!(c.kind, Kind::Files);
        assert_eq!(c.text, None);
        assert_eq!(c.size, d.len() as u64);
        assert_eq!(c.preview, "2 items in C:\\docs\na.txt\nb.txt");
        assert_eq!(c.formats, vec![("CF_15".to_string(), d), (FMT_DROP_EFFECT.to_string(), vec![1, 0, 0, 0])]);
        assert_eq!(c.hash, files_hash(&[r"C:\docs\a.txt".into(), r"C:\docs\b.txt".into()]));
        assert_ne!(c.hash, files_hash(&[r"C:\docs\a.txt".into()]));
        assert_eq!(build(&header(&[CF_HDROP]), Body::Files(vec![1, 2]), 0), Err(Skip::Unreadable));
    }

    #[test]
    fn image_clip() {
        let img = ImageClip {
            width: 3,
            height: 2,
            hash: image_hash(3, 2, &[0; 24]),
            png: vec![0x89, b'P'],
            thumb: Some(vec![7]),
            source_bytes: 64,
        };
        let c = build_image(&header(&[CF_DIB]), img, 9);
        assert_eq!(c.kind, Kind::Image);
        assert_eq!(c.size, 64);
        assert_eq!(c.preview, strings::image_preview(3, 2));
        assert_eq!(c.formats, vec![(FMT_PNG.to_string(), vec![0x89, b'P'])]);
        assert_eq!(c.thumb, Some(vec![7]));
        assert_eq!(c.text, None);
        // Same pixels in a different shape are a different image.
        assert_ne!(image_hash(3, 2, &[0; 24]), image_hash(2, 3, &[0; 24]));
        assert_ne!(image_hash(3, 2, &[0; 24]), text_hash(""));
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
        // As in M1, so clips stored then still dedupe.
        let mut m1 = Fnv128::new();
        m1.write(b"text\0abc");
        assert_eq!(text_hash("abc"), m1.finish());
    }

    #[test]
    fn export_bytes_per_kind() {
        let p = |text: Option<&str>, formats: Vec<(String, Vec<u8>)>| Payload { text: text.map(Into::into), formats };
        assert_eq!(export_bytes(Kind::Text, &p(Some("a\r\nb"), vec![])), Some(("txt", b"a\r\nb".to_vec())));
        assert_eq!(export_bytes(Kind::Text, &p(None, vec![])), None);
        let png = p(None, vec![(FMT_PNG.into(), vec![1, 2, 3])]);
        assert_eq!(export_bytes(Kind::Image, &png), Some(("png", vec![1, 2, 3])));
        let files = p(None, vec![(format_name(CF_HDROP), hdrop(&[r"C:\a.txt", r"D:\b"]))]);
        assert_eq!(export_bytes(Kind::Files, &files), Some(("txt", b"C:\\a.txt\r\nD:\\b\r\n".to_vec())));
        assert_eq!(export_bytes(Kind::Other, &files), None);
    }

    #[test]
    fn history_entries_per_kind() {
        let text = NewClip {
            created_utc: 5,
            kind: Kind::Text,
            size: 99,
            preview: "hi".into(),
            text: Some("hi there".into()),
            formats: vec![(FMT_HTML.into(), b"<b>hi</b>".to_vec())],
            thumb: None,
            hash: [0; 16],
            source_exe: Some("notepad.exe".into()),
            sensitive: false,
        };
        let h = history_entry(&text, false).unwrap();
        assert_eq!(
            (h.kind, h.text.as_deref(), h.data.as_ref(), h.created_utc),
            (Kind::Text, Some("hi there"), None, 5)
        );
        assert_eq!(h.source_exe.as_deref(), Some("notepad.exe"));
        let d = hdrop(&[r"C:\a.txt", r"D:\b"]);
        let files = NewClip {
            kind: Kind::Files,
            text: None,
            formats: vec![(format_name(CF_HDROP), d.clone()), (FMT_DROP_EFFECT.into(), vec![1, 0, 0, 0])],
            ..text.clone()
        };
        let h = history_entry(&files, false).unwrap();
        assert_eq!((h.text.as_deref(), h.data.as_deref()), (Some("C:\\a.txt\r\nD:\\b"), Some(&d[..])));
        let image = NewClip {
            kind: Kind::Image,
            text: None,
            formats: vec![(FMT_PNG.into(), b"big".to_vec())],
            thumb: Some(b"small".to_vec()),
            ..text.clone()
        };
        assert_eq!(history_entry(&image, false), None);
        assert_eq!(history_entry(&image, true).unwrap().data.as_deref(), Some(&b"small"[..]));
        let small = NewClip { thumb: None, ..image };
        assert_eq!(history_entry(&small, true).unwrap().data.as_deref(), Some(&b"big"[..]));
        assert_eq!(history_entry(&NewClip { kind: Kind::Other, ..text }, true), None);

        // And back to clipboard data.
        let p = history_payload(Kind::Files, Some("x".into()), Some(d.clone()));
        assert_eq!(p.text, None);
        assert_eq!(p.formats[0], (format_name(CF_HDROP), d));
        assert_eq!(p.formats[1].0, FMT_DROP_EFFECT);
        let p = history_payload(Kind::Image, None, Some(b"png".to_vec()));
        assert_eq!(p.formats, [(FMT_PNG.to_string(), b"png".to_vec())]);
        let p = history_payload(Kind::Text, Some("t".into()), None);
        assert_eq!((p.text.as_deref(), p.formats.len()), (Some("t"), 0));
    }

    #[test]
    fn sensitive_programs() {
        let apps = vec!["KeePassXC.exe".to_string()];
        let c = Ctx { sensitive_exes: &apps, ..ctx() };
        let mut h = header(&[CF_UNICODETEXT]);
        assert!(!is_sensitive(&h, &c));
        h.owner_exe = Some("keepassxc.EXE".into());
        assert!(is_sensitive(&h, &c));
        h.owner_exe = None;
        h.window_exe = Some("KeePassXC.exe".into());
        assert!(is_sensitive(&h, &c));
        assert!(!is_sensitive(&h, &ctx()));
    }

    #[test]
    fn sensitive_titles() {
        let titles = vec!["Bitwarden".to_string()];
        let c = Ctx { sensitive_titles: &titles, ..ctx() };
        let mut h = header(&[CF_UNICODETEXT]);
        h.window_exe = Some("chrome.exe".into());
        // No title read, or another title.
        assert!(!is_sensitive(&h, &c));
        h.window_title = Some("Inbox - Google Chrome".into());
        assert!(!is_sensitive(&h, &c));
        // Part of the title, case ignored.
        h.window_title = Some("My vault | BITWARDEN Web vault - Google Chrome".into());
        assert!(is_sensitive(&h, &c));
        h.window_title = Some("Bitwarden".into());
        assert!(is_sensitive(&h, &c));
        assert!(!is_sensitive(&h, &ctx()));
        // An empty entry matches nothing.
        let empty = vec![String::new()];
        assert!(!is_sensitive(&h, &Ctx { sensitive_titles: &empty, ..ctx() }));
    }

    #[test]
    fn sensitive_browser_popups() {
        let c = Ctx { sensitive_browser_popups: true, ..ctx() };
        // Bitwarden's toolbar popup in Chrome, as Windows reports it.
        let popup = Header {
            window_exe: Some("chrome.exe".into()),
            window_class: Some("Chrome_WidgetWin_1".into()),
            window_title: None,
            window_owned: true,
            ..header(&[CF_UNICODETEXT])
        };
        assert!(is_browser_popup(&popup));
        assert!(is_sensitive(&popup, &c));
        assert!(!is_sensitive(&popup, &ctx()));
        assert!(is_sensitive(&Header { window_exe: Some("MSEdge.EXE".into()), ..popup.clone() }, &c));
        // A browser window has a title and no owner.
        let window =
            Header { window_title: Some("Inbox - Google Chrome".into()), window_owned: false, ..popup.clone() };
        assert!(!is_sensitive(&window, &c));
        // A titled owned window (a dialog), another program's untitled
        // popup, an Electron app (same class): not browser popups.
        assert!(!is_browser_popup(&Header { window_title: Some("Print".into()), ..popup.clone() }));
        assert!(!is_browser_popup(&Header { window_exe: Some("Code.exe".into()), ..popup.clone() }));
        assert!(!is_browser_popup(&Header { window_class: Some("#32770".into()), ..popup.clone() }));
        assert!(!is_browser_popup(&Header { window_owned: false, ..popup.clone() }));
        assert!(is_browser_popup(&Header { window_title: Some(String::new()), ..popup }));
    }

    #[test]
    fn card_numbers() {
        // Test numbers of the card networks; Luhn-valid.
        for n in
            ["4111111111111111", "4111 1111 1111 1111", " 5500-0000-0000-0004\r\n", "378282246310005", "4222222222222"]
        {
            assert!(is_card_number(n), "{n}");
        }
        for n in [
            "4111111111111112",       // Luhn fails
            "411111111111",           // 12 digits
            "41111111111111111111",   // 20 digits
            "4111  1111 1111 1111",   // two spaces
            "4111 1111 1111 1111-",   // ends with a dash
            "-4111111111111111",      // starts with one
            "Order 4111111111111111", // inside a text
            "4111.1111.1111.1111",
            "",
        ] {
            assert!(!is_card_number(n), "{n}");
        }
    }

    #[test]
    fn never_record_patterns() {
        let p = vec![regex_lite::Regex::new("^secret").unwrap(), regex_lite::Regex::new("(?i)password:").unwrap()];
        assert_eq!(never_record("secret 1", &p, false), Some(NeverRecord::Pattern(1)));
        assert_eq!(never_record("my PASSWORD: x", &p, false), Some(NeverRecord::Pattern(2)));
        assert_eq!(never_record("no secret here", &p, false), None);
        assert_eq!(never_record("4111111111111111", &p, false), None);
        assert_eq!(never_record("4111111111111111", &p, true), Some(NeverRecord::CardNumber));
        assert_eq!(never_record("anything", &[], true), None);
    }
}
