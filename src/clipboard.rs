//! Reading and writing the system clipboard (PLAN.md §4, §5.4).
//!
//! Reads run on the worker thread: `GetClipboardData` blocks while the source
//! app renders a delayed format. The clipboard is held open only while bytes
//! are copied out, never while they are processed.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardOwner, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{PWSTR, w};

use crate::capture::{
    self, Body, CF_DIB, CF_HDROP, CF_LOCALE, CF_UNICODETEXT, Ctx, FMT_PNG, Header, Registered, Skip, TextBody,
};
use crate::imaging;
use crate::model::NewClip;
use crate::store::Payload;

/// Per-format cap (PLAN.md §7). Larger clips are skipped.
pub const MAX_FORMAT_BYTES: usize = 64 * 1024 * 1024;

/// Retry delays for `OpenClipboard` while another app holds it.
const OPEN_DELAYS_MS: [u64; 10] = [10, 20, 40, 80, 80, 80, 80, 80, 80, 80];

/// The sequence number right after our last write; 0 = none yet.
static OWN_SEQ: AtomicU32 = AtomicU32::new(0);

pub fn own_seq() -> u32 {
    OWN_SEQ.load(Ordering::Relaxed)
}

/// Registered formats we look for.
struct Markers {
    /// These three mean "don't record this".
    exclude: u32,
    viewer_ignore: u32,
    can_include: u32,
    /// OLE's bookkeeping formats. `OleSetClipboard(NULL)` (what .NET's
    /// `Clipboard.Clear()` calls) leaves these two behind with nothing else,
    /// so on their own they mean "empty".
    ole: [u32; 2],
    /// PNG, HTML Format, Rich Text Format.
    reg: Registered,
}

fn markers() -> &'static Markers {
    static M: OnceLock<Markers> = OnceLock::new();
    M.get_or_init(|| unsafe {
        Markers {
            exclude: RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            viewer_ignore: RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")),
            can_include: RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            ole: [RegisterClipboardFormatW(w!("DataObject")), RegisterClipboardFormatW(w!("Ole Private Data"))],
            reg: Registered {
                png: RegisterClipboardFormatW(w!("PNG")),
                html: RegisterClipboardFormatW(w!("HTML Format")),
                rtf: RegisterClipboardFormatW(w!("Rich Text Format")),
            },
        }
    })
}

/// Closes the clipboard when dropped.
struct Open;

impl Open {
    fn new(owner: Option<HWND>) -> Result<Open, String> {
        let mut last = String::new();
        for (i, delay) in std::iter::once(0).chain(OPEN_DELAYS_MS).enumerate() {
            if delay > 0 {
                std::thread::sleep(Duration::from_millis(delay));
            }
            match unsafe { OpenClipboard(owner) } {
                Ok(()) => {
                    if i > 0 {
                        crate::dlog!("OpenClipboard succeeded after {i} retries");
                    }
                    return Ok(Open);
                }
                Err(e) => last = e.to_string(),
            }
        }
        Err(format!("the clipboard is in use by another program ({last})"))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// What a read found.
pub enum Read {
    Clip(NewClip),
    /// An image, still encoded as it was on the clipboard: `format` is CF_DIB,
    /// CF_DIBV5 or PNG. Decoding it (WIC) is up to the caller.
    Image {
        header: Header,
        format: u32,
        data: Vec<u8>,
    },
    Skipped(Skip),
}

/// Reads the clipboard and turns it into a clip, or says why not. Also returns
/// the sequence number that was looked at.
pub fn read(ctx: &Ctx, now_utc_ms: i64) -> Result<(Read, u32), String> {
    let m = markers();
    let open = Open::new(None)?;
    let mut h = Header { seq: unsafe { GetClipboardSequenceNumber() }, reg: m.reg, ..Default::default() };
    if let Ok(owner) = unsafe { GetClipboardOwner() }
        && !owner.is_invalid()
    {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(owner, Some(&mut pid)) };
        if pid != 0 {
            h.owner_pid = Some(pid);
            if pid != ctx.our_pid {
                h.owner_exe = process_exe_name(pid);
            }
        }
    }
    // Only needed for the ignore list and the sensitive programs, titles and
    // browser popups.
    let popups = ctx.sensitive_browser_popups;
    let titles = popups || !ctx.sensitive_titles.is_empty();
    if !ctx.ignore_exes.is_empty() || !ctx.ignore_classes.is_empty() || !ctx.sensitive_exes.is_empty() || titles {
        let front = unsafe { GetForegroundWindow() };
        let (exe, class) = crate::foreground::window_program(front);
        h.window_exe = exe;
        h.window_class = class;
        if titles {
            h.window_title = crate::foreground::window_title(front);
        }
        if popups {
            h.window_owned = crate::foreground::has_owner(front);
        }
    }
    let mut f = 0;
    loop {
        f = unsafe { EnumClipboardFormats(f) };
        if f == 0 {
            break;
        }
        // Left out, so a clipboard holding only these counts as empty.
        if !m.ole.contains(&f) {
            h.formats.push(f);
        }
    }
    // Names only, never contents; once per change.
    if crate::logger::enabled() && h.seq != ctx.last_seq {
        let names: Vec<String> = h.formats.iter().map(|&f| format_label(f)).collect();
        let list = if names.is_empty() { "(empty)".to_string() } else { names.join(", ") };
        crate::dlog!("clipboard seq {}: {list}", h.seq);
    }
    h.exclude_marker = h.formats.iter().any(|&f| f != 0 && (f == m.exclude || f == m.viewer_ignore));
    if m.can_include != 0 && h.formats.contains(&m.can_include) {
        h.can_include_in_history = match unsafe { read_format(m.can_include, 64) } {
            Ok(Some(b)) if b.len() >= 4 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            // Unreadable: err on the side of privacy.
            _ => Some(0),
        };
    }
    let seq = h.seq;
    let wanted = match capture::check_header(&h, ctx) {
        Ok(w) => w,
        Err(skip) => return Ok((Read::Skipped(skip), seq)),
    };
    h.sensitive = capture::is_sensitive(&h, ctx);
    let skipped = |s| Ok((Read::Skipped(s), seq));

    let body = if wanted.files {
        match unsafe { read_format(CF_HDROP, MAX_FORMAT_BYTES) } {
            Ok(Some(d)) => Body::Files(d),
            Ok(None) => return skipped(Skip::Unreadable),
            Err(TooBig) => return skipped(Skip::TooBig),
        }
    } else {
        let text = if wanted.text {
            match unsafe { read_format(CF_UNICODETEXT, MAX_FORMAT_BYTES) } {
                Ok(t) => t.map(|t| t.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<u16>>()),
                Err(TooBig) => return skipped(Skip::TooBig),
            }
        } else {
            None
        };
        // Blank text next to an image is a placeholder: take the image.
        let text = text.filter(|u| wanted.image.is_none() || !capture::is_blank(u));
        match (text, wanted.image) {
            (Some(units), _) => {
                // Optional formats: one that is missing or too big is left out.
                let opt =
                    |f: u32| if f == 0 { None } else { unsafe { read_format(f, MAX_FORMAT_BYTES) }.ok().flatten() };
                Body::Text(TextBody {
                    bytes: units.len() * 2,
                    units,
                    locale: unsafe { read_format(CF_LOCALE, 64) }.ok().flatten(),
                    html: opt(m.reg.html),
                    rtf: opt(m.reg.rtf),
                })
            }
            (None, Some(format)) => {
                return match unsafe { read_format(format, MAX_FORMAT_BYTES) } {
                    Ok(Some(data)) => Ok((Read::Image { header: h, format, data }, seq)),
                    Ok(None) => skipped(Skip::Unreadable),
                    Err(TooBig) => skipped(Skip::TooBig),
                };
            }
            (None, None) => return skipped(Skip::EmptyText),
        }
    };
    drop(open);

    Ok(match capture::build(&h, body, now_utc_ms) {
        Ok(c) => (Read::Clip(c), seq),
        Err(skip) => (Read::Skipped(skip), seq),
    })
}

/// Decodes an image that `read` returned.
pub fn decode_image(format: u32, data: &[u8]) -> Result<imaging::Pixels, String> {
    let mut px = if format == markers().reg.png { imaging::decode(data) } else { imaging::decode_dib(data) }?;
    imaging::fix_alpha(&mut px.data);
    Ok(px)
}

/// True if `format` is the PNG clipboard format.
pub fn is_png(format: u32) -> bool {
    format != 0 && format == markers().reg.png
}

struct TooBig;

/// A format's registered name, or `CF_<id>` for a standard one.
fn format_label(f: u32) -> String {
    let mut buf = [0u16; 128];
    let n = if f >= 0xC000 { unsafe { GetClipboardFormatNameW(f, &mut buf) } } else { 0 };
    if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { capture::format_name(f) }
}

/// Copies one format's bytes. `Ok(None)` if it is absent or unreadable.
/// The clipboard must be open.
unsafe fn read_format(format: u32, max: usize) -> Result<Option<Vec<u8>>, TooBig> {
    let Ok(handle) = (unsafe { GetClipboardData(format) }) else { return Ok(None) };
    let hg = HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(hg) };
    if size == 0 {
        return Ok(None);
    }
    if size > max {
        return Err(TooBig);
    }
    let p = unsafe { GlobalLock(hg) };
    if p.is_null() {
        return Ok(None);
    }
    let v = unsafe { std::slice::from_raw_parts(p.cast::<u8>(), size) }.to_vec();
    unsafe {
        let _ = GlobalUnlock(hg);
    }
    Ok(Some(v))
}

/// The exe file name of a process, such as `notepad.exe`.
pub fn process_exe_name(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string())
    }
}

/// True if `format` is on the clipboard. Doesn't need the clipboard open.
pub fn has_format(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// Replaces the clipboard with `items` (format id, bytes) and records the new
/// sequence number as our own, so the change isn't captured.
pub fn write(owner: Option<HWND>, items: &[(u32, &[u8])]) -> Result<(), String> {
    let open = Open::new(owner)?;
    unsafe { EmptyClipboard() }.map_err(|e| format!("EmptyClipboard: {e}"))?;
    for &(format, data) in items {
        unsafe {
            let hg = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)).map_err(|e| format!("GlobalAlloc: {e}"))?;
            let p = GlobalLock(hg);
            if p.is_null() {
                let _ = GlobalFree(Some(hg));
                return Err("GlobalLock failed".into());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p.cast::<u8>(), data.len());
            let _ = GlobalUnlock(hg);
            // On success the system owns the memory.
            if let Err(e) = SetClipboardData(format, Some(HANDLE(hg.0))) {
                let _ = GlobalFree(Some(hg));
                return Err(format!("SetClipboardData({format}): {e}"));
            }
        }
    }
    drop(open);
    OWN_SEQ.store(unsafe { GetClipboardSequenceNumber() }, Ordering::Relaxed);
    Ok(())
}

/// CF_UNICODETEXT bytes for `s`, NUL-terminated.
pub fn text_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Puts a stored clip back on the clipboard: its formats in stored order (rich
/// formats such as HTML come first), then the text and its locale. An image
/// is stored as PNG only; a CF_DIB made from it follows, since most programs
/// (Paint among them) read only bitmaps. Windows derives the other bitmap
/// formats from that.
pub fn write_payload(owner: Option<HWND>, p: &Payload) -> Result<(), String> {
    let locale = capture::format_name(CF_LOCALE);
    let text = p.text.as_deref().map(text_bytes);
    let dib = match p.formats.iter().find(|(n, _)| n == FMT_PNG) {
        Some((_, png)) => {
            Some(imaging::decode(png).map(|px| imaging::to_dib(&px)).map_err(|e| format!("the stored image: {e}"))?)
        }
        None => None,
    };
    let mut items: Vec<(u32, &[u8])> = Vec::with_capacity(p.formats.len() + 2);
    for (name, data) in p.formats.iter().filter(|(n, _)| *n != locale) {
        match format_id(name) {
            Some(id) => items.push((id, data)),
            None => crate::dlog!("paste: unknown clipboard format {name:?} left out"),
        }
    }
    if let Some(t) = &text {
        items.push((CF_UNICODETEXT, t));
    }
    for (_, data) in p.formats.iter().filter(|(n, _)| *n == locale) {
        items.push((CF_LOCALE, data));
    }
    if let Some(d) = &dib {
        items.push((CF_DIB, d));
    }
    write(owner, &items)
}

/// The clipboard format id for a stored name.
fn format_id(name: &str) -> Option<u32> {
    if let Some(id) = capture::standard_format_id(name) {
        return Some(id);
    }
    if name.is_empty() || name.starts_with("CF_") {
        return None;
    }
    let w = crate::wide::to_wide(name);
    match unsafe { RegisterClipboardFormatW(windows::core::PCWSTR(w.as_ptr())) } {
        0 => None,
        id => Some(id),
    }
}

/// What kind of data is on the clipboard, judged from the formats offered
/// without reading any of them, in the order capture prefers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offered {
    Nothing,
    Text,
    Image,
    Files,
    Other,
}

pub fn offered() -> Offered {
    const CF_BITMAP: u32 = 2;
    if has_format(CF_HDROP) {
        Offered::Files
    } else if has_format(CF_UNICODETEXT) {
        Offered::Text
    } else if [CF_DIB, capture::CF_DIBV5, CF_BITMAP, markers().reg.png].into_iter().any(|f| f != 0 && has_format(f)) {
        Offered::Image
    } else if unsafe { CountClipboardFormats() }
        > markers().ole.into_iter().filter(|&f| f != 0 && has_format(f)).count() as i32
    {
        Offered::Other
    } else {
        Offered::Nothing
    }
}

pub fn sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// These change the real clipboard of the logged-on user, and anything else
/// recording it (Windows clipboard history, another clipboard manager) will see
/// the test text. Run on demand: `cargo test -- --ignored --test-threads=1 clipboard`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::tests::default_ignore;

    fn ctx() -> Ctx<'static> {
        Ctx {
            own_seq: own_seq(),
            our_pid: 1,
            last_seq: 0,
            skip_private: true,
            ignore_exes: default_ignore(),
            ignore_classes: &[],
            sensitive_exes: &[],
            sensitive_titles: &[],
            sensitive_browser_popups: false,
        }
    }

    /// Saves the clipboard text and puts it back afterwards.
    struct Restore(Option<Vec<u8>>);
    impl Restore {
        fn save() -> Restore {
            let _o = Open::new(None).unwrap();
            Restore(unsafe { read_format(CF_UNICODETEXT, MAX_FORMAT_BYTES) }.ok().flatten())
        }
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            match &self.0 {
                Some(t) => write(None, &[(CF_UNICODETEXT, t)]).unwrap(),
                None => write(None, &[]).unwrap(),
            }
        }
    }

    #[test]
    #[ignore]
    fn own_write_is_skipped_and_foreign_write_is_read() {
        let _r = Restore::save();
        write(None, &[(CF_UNICODETEXT, &text_bytes("clipjump-rs test \u{e9}"))]).unwrap();
        let (r, seq) = read(&ctx(), 5).unwrap();
        assert!(matches!(r, Read::Skipped(Skip::OwnWrite)));
        assert_eq!(seq, own_seq());
        // Pretend someone else wrote it.
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 5).unwrap();
        let Read::Clip(c) = r else { panic!("not read") };
        assert_eq!(c.text.as_deref(), Some("clipjump-rs test \u{e9}"));
        // Windows adds CF_LOCALE when text is set.
        assert!(c.formats.iter().any(|(n, _)| n == "CF_16"));
        // The same sequence number again is a no-op.
        let (r, _) = read(&Ctx { own_seq: 0, last_seq: seq, ..ctx() }, 5).unwrap();
        assert!(matches!(r, Read::Skipped(Skip::Unchanged)));
    }

    #[test]
    #[ignore]
    fn stored_payload_round_trips() {
        let _r = Restore::save();
        let p = Payload {
            text: Some("clipjump-rs paste \u{1F600}".into()),
            formats: vec![("CF_16".into(), 0x041Du32.to_le_bytes().to_vec()), ("CF_bogus".into(), vec![1])],
        };
        write_payload(None, &p).unwrap();
        assert_eq!(offered(), Offered::Text);
        assert_eq!(sequence_number(), own_seq());
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap();
        let Read::Clip(c) = r else { panic!("not read") };
        assert_eq!(c.text, p.text);
        assert_eq!(c.formats, vec![("CF_16".to_string(), 0x041Du32.to_le_bytes().to_vec())]);
    }

    #[test]
    #[ignore]
    fn ole_leftovers_count_as_empty() {
        let _r = Restore::save();
        let m = markers();
        // What OleSetClipboard(NULL) leaves: the two OLE formats and nothing else.
        write(None, &[(m.ole[0], &[0u8; 4][..]), (m.ole[1], &[0u8; 4][..])]).unwrap();
        assert_eq!(offered(), Offered::Nothing);
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Skipped(Skip::Empty)));
        // With real data next to them they change nothing.
        write(None, &[(m.ole[0], &[0u8; 4][..]), (CF_UNICODETEXT, &text_bytes("x")), (m.ole[1], &[0u8; 4][..])])
            .unwrap();
        assert_eq!(offered(), Offered::Text);
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Clip(_)));
        write(None, &[]).unwrap();
        assert_eq!(offered(), Offered::Nothing);
    }

    fn read_foreign() -> Read {
        read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap().0
    }

    #[test]
    #[ignore]
    fn image_round_trips_with_a_dib_beside_it() {
        let _r = Restore::save();
        // 2 x 1: opaque blue, half-transparent red.
        let px = imaging::Pixels { width: 2, height: 1, data: vec![255, 0, 0, 255, 0, 0, 255, 128] };
        let png = imaging::encode_png(&px).unwrap();
        write_payload(None, &Payload { text: None, formats: vec![(FMT_PNG.into(), png.clone())] }).unwrap();
        assert_eq!(offered(), Offered::Image);
        assert!(has_format(CF_DIB), "a DIB is offered next to the PNG");
        let Read::Image { format, data, .. } = read_foreign() else { panic!("not an image") };
        assert!(is_png(format));
        assert_eq!(data, png, "the PNG is read back unchanged");
        assert_eq!(decode_image(format, &data).unwrap().data, px.data);

        // A program that offers only a bitmap: the DIB is read.
        let dib = imaging::to_dib(&px);
        write(None, &[(CF_DIB, &dib)]).unwrap();
        let Read::Image { format, data, .. } = read_foreign() else { panic!("not an image") };
        assert_eq!(format, CF_DIB);
        // Drawn over white: the red pixel is pink, and both are opaque.
        assert_eq!(decode_image(format, &data).unwrap().data, [255, 0, 0, 255, 127, 127, 255, 255]);
    }

    #[test]
    #[ignore]
    fn blank_text_beside_an_image_is_an_image() {
        let _r = Restore::save();
        let px = imaging::Pixels { width: 1, height: 1, data: vec![1, 2, 3, 255] };
        let png = imaging::encode_png(&px).unwrap();
        let id = format_id(FMT_PNG).unwrap();
        write(None, &[(CF_UNICODETEXT, &text_bytes(" \u{FFFC}")), (id, &png)]).unwrap();
        assert!(matches!(read_foreign(), Read::Image { .. }));
        // Real text next to an image (Excel cells) stays text.
        write(None, &[(CF_UNICODETEXT, &text_bytes("A1")), (id, &png)]).unwrap();
        let Read::Clip(c) = read_foreign() else { panic!("not text") };
        assert_eq!(c.text.as_deref(), Some("A1"));
    }

    #[test]
    #[ignore]
    fn files_round_trip_and_paste_as_copy() {
        let _r = Restore::save();
        let mut hdrop = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        for p in [r"C:\clipjump-rs-test\a.txt", r"C:\clipjump-rs-test\b.txt"] {
            hdrop.extend(p.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        hdrop.extend([0, 0]);
        // As Explorer offers a cut.
        let effect = format_id(capture::FMT_DROP_EFFECT).unwrap();
        write(None, &[(CF_HDROP, &hdrop), (effect, &2u32.to_le_bytes())]).unwrap();
        assert_eq!(offered(), Offered::Files);
        let Read::Clip(c) = read_foreign() else { panic!("not read") };
        assert_eq!(c.kind, crate::model::Kind::Files);
        assert!(c.preview.starts_with("2 items in C:\\clipjump-rs-test"), "{}", c.preview);
        // Stored as a copy.
        assert_eq!(c.formats[1], (capture::FMT_DROP_EFFECT.to_string(), vec![1, 0, 0, 0]));

        write_payload(None, &Payload { text: None, formats: c.formats.clone() }).unwrap();
        let Read::Clip(again) = read_foreign() else { panic!("not read") };
        assert_eq!(again.hash, c.hash);
        assert_eq!(again.formats, c.formats);
    }

    #[test]
    #[ignore]
    fn rich_text_round_trips() {
        let _r = Restore::save();
        let html = b"Version:0.9\r\nStartHTML:0\r\n<b>bold</b>".to_vec();
        let rtf = b"{\\rtf1 {\\b bold}}".to_vec();
        let p = Payload {
            text: Some("bold".into()),
            formats: vec![
                (capture::FMT_HTML.into(), html.clone()),
                (capture::FMT_RTF.into(), rtf.clone()),
                ("CF_16".into(), 0x0409u32.to_le_bytes().to_vec()),
            ],
        };
        write_payload(None, &p).unwrap();
        // Rich formats first, then the text and its locale.
        let order: Vec<u32> = {
            let _o = Open::new(None).unwrap();
            let mut v = Vec::new();
            let mut f = 0;
            while {
                f = unsafe { EnumClipboardFormats(f) };
                f != 0
            } {
                v.push(f);
            }
            v
        };
        let reg = markers().reg;
        let pos = |f: u32| order.iter().position(|&x| x == f).unwrap();
        assert!(pos(reg.html) < pos(reg.rtf) && pos(reg.rtf) < pos(CF_UNICODETEXT), "{order:?}");
        assert!(pos(CF_UNICODETEXT) < pos(CF_LOCALE), "{order:?}");

        let Read::Clip(c) = read_foreign() else { panic!("not read") };
        assert_eq!(c.text.as_deref(), Some("bold"));
        let names: Vec<&str> = c.formats.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, [capture::FMT_HTML, capture::FMT_RTF, "CF_16"]);
        assert_eq!(c.hash, capture::text_hash("bold"));
    }

    #[test]
    #[ignore]
    fn exclusion_markers_are_respected() {
        let _r = Restore::save();
        let m = markers();
        let secret = text_bytes("clipjump-rs secret");
        write(None, &[(CF_UNICODETEXT, &secret), (m.exclude, &[])]).unwrap();
        assert!(has_format(m.exclude));
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Skipped(Skip::Excluded)));
        // skip_private off: recorded.
        let (r, _) = read(&Ctx { own_seq: 0, skip_private: false, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Clip(c) if c.text.as_deref() == Some("clipjump-rs secret")));

        write(None, &[(CF_UNICODETEXT, &secret), (m.can_include, &0u32.to_le_bytes())]).unwrap();
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Skipped(Skip::Excluded)));
        let (r, _) = read(&Ctx { own_seq: 0, skip_private: false, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Clip(_)));

        write(None, &[(CF_UNICODETEXT, &secret), (m.can_include, &1u32.to_le_bytes())]).unwrap();
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Clip(_)));
    }
}
