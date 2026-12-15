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
    CloseClipboard, CountClipboardFormats, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::{PWSTR, w};

use crate::capture::{self, Body, CF_LOCALE, CF_UNICODETEXT, Ctx, Header, Skip};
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

/// Registered formats that mean "don't record this".
struct Markers {
    exclude: u32,
    viewer_ignore: u32,
    can_include: u32,
    /// OLE's bookkeeping formats. `OleSetClipboard(NULL)` (what .NET's
    /// `Clipboard.Clear()` calls) leaves these two behind with nothing else,
    /// so on their own they mean "empty".
    ole: [u32; 2],
}

fn markers() -> &'static Markers {
    static M: OnceLock<Markers> = OnceLock::new();
    M.get_or_init(|| unsafe {
        Markers {
            exclude: RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            viewer_ignore: RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")),
            can_include: RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            ole: [RegisterClipboardFormatW(w!("DataObject")), RegisterClipboardFormatW(w!("Ole Private Data"))],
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
    Skipped(Skip),
}

/// Reads the clipboard and turns it into a clip, or says why not. Also returns
/// the sequence number that was looked at.
pub fn read(ctx: &Ctx, now_utc_ms: i64) -> Result<(Read, u32), String> {
    let m = markers();
    let open = Open::new(None)?;
    let mut h = Header { seq: unsafe { GetClipboardSequenceNumber() }, ..Default::default() };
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
    h.exclude_marker = h.formats.iter().any(|&f| f != 0 && (f == m.exclude || f == m.viewer_ignore));
    if m.can_include != 0 && h.formats.contains(&m.can_include) {
        h.can_include_in_history = match unsafe { read_format(m.can_include, 64) } {
            Ok(Some(b)) if b.len() >= 4 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            // Unreadable: err on the side of privacy.
            _ => Some(0),
        };
    }
    let seq = h.seq;
    if let Err(skip) = capture::check_header(&h, ctx) {
        return Ok((Read::Skipped(skip), seq));
    }

    let text = match unsafe { read_format(CF_UNICODETEXT, MAX_FORMAT_BYTES) } {
        Ok(Some(t)) => t,
        Ok(None) => return Ok((Read::Skipped(Skip::EmptyText), seq)),
        Err(TooBig) => return Ok((Read::Skipped(Skip::TooBig), seq)),
    };
    let locale = unsafe { read_format(CF_LOCALE, 64) }.ok().flatten();
    drop(open);

    let body = Body {
        text_bytes: text.len(),
        text_units: text.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect(),
        locale,
    };
    Ok(match capture::build(&h, &body, now_utc_ms) {
        Ok(c) => (Read::Clip(c), seq),
        Err(skip) => (Read::Skipped(skip), seq),
    })
}

struct TooBig;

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
fn process_exe_name(pid: u32) -> Option<String> {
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

/// Puts a stored clip back on the clipboard: its text first, then its other
/// formats in stored order.
pub fn write_payload(owner: Option<HWND>, p: &Payload) -> Result<(), String> {
    let text = p.text.as_deref().map(text_bytes);
    let mut items: Vec<(u32, &[u8])> = Vec::with_capacity(p.formats.len() + 1);
    if let Some(t) = &text {
        items.push((CF_UNICODETEXT, t));
    }
    for (name, data) in &p.formats {
        match format_id(name) {
            Some(id) => items.push((id, data)),
            None => crate::dlog!("paste: unknown clipboard format {name:?} left out"),
        }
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
/// without reading any of them.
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
    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;
    const CF_DIBV5: u32 = 17;
    if has_format(CF_HDROP) {
        Offered::Files
    } else if [CF_DIB, CF_DIBV5, CF_BITMAP].into_iter().any(has_format) {
        Offered::Image
    } else if has_format(CF_UNICODETEXT) {
        Offered::Text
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
    use crate::capture::DEFAULT_IGNORE_EXES;

    fn ctx() -> Ctx<'static> {
        Ctx { own_seq: own_seq(), our_pid: 1, last_seq: 0, ignore_exes: DEFAULT_IGNORE_EXES }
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

        write(None, &[(CF_UNICODETEXT, &secret), (m.can_include, &0u32.to_le_bytes())]).unwrap();
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Skipped(Skip::Excluded)));

        write(None, &[(CF_UNICODETEXT, &secret), (m.can_include, &1u32.to_le_bytes())]).unwrap();
        let (r, _) = read(&Ctx { own_seq: 0, ..ctx() }, 0).unwrap();
        assert!(matches!(r, Read::Clip(_)));
    }
}
