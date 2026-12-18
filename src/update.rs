//! Check for updates (PLAN.md §10, decision 22): only when you choose
//! "Check for updates..." in the tray menu or About. Nothing runs at startup
//! or in the background.
//!
//! A thread of its own asks GitHub for the latest published release with
//! WinHTTP (no extra crate), so a slow network never holds up the worker's
//! captures, and posts the result to the app window. The request carries
//! only a generic User-Agent, `clipjump-rs/<version>`. Draft and pre-release
//! releases aren't returned by `releases/latest`, so only published releases
//! count.
//!
//! The reply is read without serde: `top_level_strings` pulls the string
//! values of the outer object, and `judge` compares the versions.

use std::cmp::Ordering;
use std::ffi::c_void;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts,
};
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TDCBF_CANCEL_BUTTON, TDCBF_OK_BUTTON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_USE_HICON_MAIN, TaskDialogIndirect,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, PostMessageW};
use windows::core::{PCWSTR, w};

use crate::wide::to_wide;
use crate::{dlog, res, strings};

const HOST: PCWSTR = w!("api.github.com");
const PATH: PCWSTR = w!("/repos/droidgren/clipjump-rs/releases/latest");
/// Release pages we are willing to open.
const RELEASES_PAGE: &str = "https://github.com/droidgren/clipjump-rs/releases/";
const TIMEOUT_MS: i32 = 10_000;
/// A release's JSON is a few KB; more than this isn't a release.
const MAX_REPLY: usize = 1 << 20;

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// A newer release, and its page.
    Newer { version: String, url: String },
    /// This version is the latest release, or newer than it.
    Latest { latest: String },
}

pub type Outcome = Result<Verdict, String>;

/// Starts the check; `msg` is posted to `hwnd` with the result's box in
/// lParam (take it with `take`).
pub fn start(hwnd: HWND, msg: u32) {
    let target = hwnd.0 as isize;
    let spawned = std::thread::Builder::new().name("update-check".into()).spawn(move || {
        let outcome = check();
        dlog!("update check: {outcome:?}");
        let raw = Box::into_raw(Box::new(outcome));
        if unsafe { PostMessageW(Some(HWND(target as *mut c_void)), msg, WPARAM(0), LPARAM(raw as isize)) }.is_err() {
            drop(unsafe { Box::from_raw(raw) });
        }
    });
    if let Err(e) = spawned {
        let raw = Box::into_raw(Box::new(Err::<Verdict, String>(e.to_string())));
        if unsafe { PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(raw as isize)) }.is_err() {
            drop(unsafe { Box::from_raw(raw) });
        }
    }
}

/// The result `start` posted.
///
/// # Safety
/// `lparam` must come from the message `start` posted, and be taken once.
pub unsafe fn take(lparam: LPARAM) -> Outcome {
    *unsafe { Box::from_raw(lparam.0 as *mut Outcome) }
}

fn check() -> Outcome {
    let (status, body) = fetch(PATH)?;
    judge(strings::VERSION, status, &body)
}

/// Decides from GitHub's reply (`status`, `body`) whether `current` is out
/// of date.
pub fn judge(current: &str, status: u32, body: &str) -> Outcome {
    match status {
        200 => {}
        404 => return Err(strings::UPDATE_NO_RELEASE.into()),
        403 | 429 => return Err(strings::UPDATE_RATE_LIMIT.into()),
        s => return Err(strings::update_http_status(s)),
    }
    let fields = top_level_strings(body).ok_or(strings::UPDATE_BAD_REPLY)?;
    let get = |k: &str| fields.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
    let (Some(tag), Some(url)) = (get("tag_name"), get("html_url")) else {
        return Err(strings::UPDATE_BAD_REPLY.into());
    };
    if !url.starts_with(RELEASES_PAGE) {
        return Err(strings::UPDATE_BAD_REPLY.into());
    }
    let latest = Version::parse(tag).ok_or(strings::UPDATE_BAD_REPLY)?;
    let ours = Version::parse(current).ok_or(strings::UPDATE_BAD_REPLY)?;
    let version = tag.strip_prefix('v').unwrap_or(tag).to_string();
    Ok(if latest.cmp(&ours) == Ordering::Greater {
        Verdict::Newer { version, url: url.to_string() }
    } else {
        Verdict::Latest { latest: version }
    })
}

/// `X.Y.Z`, with an optional leading `v` and `-pre` suffix. A pre-release
/// comes before its release.
#[derive(Debug, PartialEq, Eq)]
struct Version {
    core: [u64; 3],
    pre: Option<String>,
}

impl Version {
    fn parse(s: &str) -> Option<Version> {
        let s = s.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
            Some(_) => return None,
            None => (s, None),
        };
        let mut parts = core.split('.');
        let mut out = [0u64; 3];
        for n in &mut out {
            let p = parts.next()?;
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *n = p.parse().ok()?;
        }
        parts.next().is_none().then_some(Version { core: out, pre })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The keys and string values of a JSON object's own members (not those of
/// nested objects or arrays). None if it isn't a well-formed object.
fn top_level_strings(json: &str) -> Option<Vec<(String, String)>> {
    let b = json.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut seen_object = false;
    // At depth 1: the last string read, until ':' makes it a key.
    let mut pending: Option<String> = None;
    // At depth 1: the key whose value comes next.
    let mut key: Option<String> = None;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let (s, next) = read_string(json, i)?;
                i = next;
                if depth == 1 {
                    match key.take() {
                        Some(k) => out.push((k, s)),
                        None => pending = Some(s),
                    }
                }
                continue;
            }
            b':' if depth == 1 => key = Some(pending.take()?),
            b'{' | b'[' => {
                if depth == 0 {
                    if seen_object || b[i] != b'{' {
                        return None;
                    }
                    seen_object = true;
                }
                depth += 1;
                key = None;
            }
            b'}' | b']' => depth = depth.checked_sub(1)?,
            b',' if depth == 1 => {
                pending = None;
                key = None;
            }
            c if c.is_ascii_whitespace() => {}
            _ if depth == 0 => return None,
            _ if depth == 1 => key = None,
            _ => {}
        }
        i += 1;
    }
    (seen_object && depth == 0).then_some(out)
}

/// The JSON string starting at the quote at `start`, and the index after its
/// closing quote.
fn read_string(json: &str, start: usize) -> Option<(String, usize)> {
    let b = json.as_bytes();
    let mut s = String::new();
    let mut units: Vec<u16> = Vec::new();
    let mut i = start + 1;
    let flush = |units: &mut Vec<u16>, s: &mut String| {
        s.extend(char::decode_utf16(units.drain(..)).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)));
    };
    loop {
        match *b.get(i)? {
            b'"' => {
                flush(&mut units, &mut s);
                return Some((s, i + 1));
            }
            b'\\' => {
                let e = *b.get(i + 1)?;
                if e == b'u' {
                    let hex = json.get(i + 2..i + 6)?;
                    units.push(u16::from_str_radix(hex, 16).ok()?);
                    i += 6;
                    continue;
                }
                flush(&mut units, &mut s);
                s.push(match e {
                    b'"' => '"',
                    b'\\' => '\\',
                    b'/' => '/',
                    b'b' => '\u{8}',
                    b'f' => '\u{c}',
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    _ => return None,
                });
                i += 2;
            }
            _ => {
                flush(&mut units, &mut s);
                // Copy up to the next quote or backslash (UTF-8 safe: both
                // are ASCII).
                let end = b[i..].iter().position(|&c| c == b'"' || c == b'\\').map_or(b.len(), |p| i + p);
                s.push_str(json.get(i..end)?);
                i = end;
            }
        }
    }
}

/// Closes a WinHTTP handle when dropped.
struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void, step: &str) -> Result<Handle, String> {
        if h.is_null() { Err(winhttp_error(step)) } else { Ok(Handle(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// GETs `path` (the latest release) from GitHub's API: the HTTP status and
/// the body.
fn fetch(path: PCWSTR) -> Result<(u32, String), String> {
    let agent = to_wide(&format!("clipjump-rs/{}", strings::VERSION));
    unsafe {
        let session = Handle::new(
            WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0),
            "WinHttpOpen",
        )?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)
            .map_err(|_| winhttp_error("WinHttpSetTimeouts"))?;
        let connect = Handle::new(WinHttpConnect(session.0, HOST, INTERNET_DEFAULT_HTTPS_PORT, 0), "WinHttpConnect")?;
        let request = Handle::new(
            WinHttpOpenRequest(
                connect.0,
                w!("GET"),
                path,
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ),
            "WinHttpOpenRequest",
        )?;
        let headers: Vec<u16> = "Accept: application/vnd.github+json\r\n".encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)
            .map_err(|_| winhttp_error("WinHttpSendRequest"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|_| winhttp_error("WinHttpReceiveResponse"))?;

        let mut status = 0u32;
        let mut len = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|_| winhttp_error("WinHttpQueryHeaders"))?;

        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut avail).map_err(|_| winhttp_error("WinHttpQueryDataAvailable"))?;
            if avail == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + avail as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, body[start..].as_mut_ptr().cast(), avail, &mut read)
                .map_err(|_| winhttp_error("WinHttpReadData"))?;
            body.truncate(start + read as usize);
            if read == 0 {
                break;
            }
            if body.len() > MAX_REPLY {
                return Err(strings::UPDATE_BAD_REPLY.into());
            }
        }
        Ok((status, String::from_utf8_lossy(&body).into_owned()))
    }
}

/// The last WinHTTP error, in words. Its messages live in winhttp.dll, which
/// `FormatMessage` doesn't search, so the common ones are named here.
fn winhttp_error(step: &str) -> String {
    let e = windows::core::Error::from_thread();
    let code = (e.code().0 as u32) & 0xFFFF;
    dlog!("update check: {step} failed: {code}");
    match code {
        12002 => strings::UPDATE_TIMEOUT.into(),
        12007 | 12029 | 12030 => strings::UPDATE_NO_CONNECTION.into(),
        12175 | 12038 | 12037 | 12044 | 12045 => strings::UPDATE_NOT_SECURE.into(),
        c => strings::update_error_code(c),
    }
}

const ID_OPEN: i32 = 100;

/// Shows the result; with a newer release, "Open the release page" opens it.
/// Modal: call it with the app state released.
pub fn show(hinst: HINSTANCE, outcome: &Outcome) {
    let title = to_wide(strings::UPDATE_TITLE);
    let (main, content) = match outcome {
        Ok(Verdict::Newer { version, .. }) => {
            (strings::update_available(version), strings::update_available_detail(strings::VERSION))
        }
        Ok(Verdict::Latest { latest }) => {
            (strings::UPDATE_LATEST.to_string(), strings::update_latest_detail(strings::VERSION, latest))
        }
        Err(e) => (strings::UPDATE_FAILED.to_string(), e.clone()),
    };
    let main = to_wide(&main);
    let content = to_wide(&content);
    let open = to_wide(strings::UPDATE_OPEN_PAGE);
    let buttons = [TASKDIALOG_BUTTON { nButtonID: ID_OPEN, pszButtonText: PCWSTR(open.as_ptr()) }];
    let newer = matches!(outcome, Ok(Verdict::Newer { .. }));

    let icon = res::load_app_icon(hinst, true).ok();
    let mut flags = TDF_ALLOW_DIALOG_CANCELLATION;
    let mut main_icon = TASKDIALOGCONFIG_0::default();
    if let Some(i) = icon {
        flags |= TDF_USE_HICON_MAIN;
        main_icon.hMainIcon = i;
    }
    // TASKDIALOGCONFIG is packed(1): set every field here, never through a reference.
    let cfg = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        // No owner, as About: its own taskbar button.
        hwndParent: HWND::default(),
        hInstance: hinst,
        dwFlags: flags,
        dwCommonButtons: if newer { TDCBF_CANCEL_BUTTON } else { TDCBF_OK_BUTTON },
        pszWindowTitle: PCWSTR(title.as_ptr()),
        Anonymous1: main_icon,
        pszMainInstruction: PCWSTR(main.as_ptr()),
        pszContent: PCWSTR(content.as_ptr()),
        cButtons: if newer { buttons.len() as u32 } else { 0 },
        pButtons: if newer { buttons.as_ptr() } else { std::ptr::null() },
        nDefaultButton: if newer { ID_OPEN } else { 0 },
        ..Default::default()
    };
    let mut pressed = 0i32;
    if let Err(e) = unsafe { TaskDialogIndirect(&cfg, Some(&mut pressed), None, None) } {
        dlog!("TaskDialogIndirect failed: {e}");
    }
    if let Some(i) = icon {
        unsafe {
            let _ = DestroyIcon(i);
        }
    }
    if pressed == ID_OPEN
        && let Ok(Verdict::Newer { url, .. }) = outcome
        && let Err(e) = crate::launch::open(url, None)
    {
        dlog!("cannot open the release page: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(tag: &str) -> String {
        // The shape of GitHub's reply, with a nested html_url before the
        // release's own.
        format!(
            r#"{{"url":"https://api.github.com/repos/droidgren/clipjump-rs/releases/1",
            "author":{{"login":"droidgren","html_url":"https://github.com/droidgren","tag_name":"v9.9.9"}},
            "html_url":"https://github.com/droidgren/clipjump-rs/releases/tag/{tag}",
            "id":1,"draft":false,"prerelease":false,"tag_name":"{tag}","name":"Clipjump Rust {tag}",
            "assets":[{{"name":"x","tag_name":"v9.9.9"}}],"body":"Fixes \"quotes\" \\ and \u00e9 \ud83d\ude00"}}"#
        )
    }

    fn newer(v: &str, tag: &str) -> Verdict {
        Verdict::Newer {
            version: v.into(),
            url: format!("https://github.com/droidgren/clipjump-rs/releases/tag/{tag}"),
        }
    }

    #[test]
    fn newer_same_older() {
        assert_eq!(judge("0.6.0", 200, &reply("v0.7.0")), Ok(newer("0.7.0", "v0.7.0")));
        assert_eq!(judge("0.6.9", 200, &reply("v0.10.0")), Ok(newer("0.10.0", "v0.10.0")));
        assert_eq!(judge("0.7.0", 200, &reply("v0.7.0")), Ok(Verdict::Latest { latest: "0.7.0".into() }));
        assert_eq!(judge("0.8.0", 200, &reply("v0.7.0")), Ok(Verdict::Latest { latest: "0.7.0".into() }));
        assert_eq!(judge("1.0.0", 200, &reply("0.9.9")), Ok(Verdict::Latest { latest: "0.9.9".into() }));
    }

    #[test]
    fn pre_release_suffix() {
        // A release is newer than its pre-releases, and not the other way round.
        assert_eq!(judge("0.7.0-beta.1", 200, &reply("v0.7.0")), Ok(newer("0.7.0", "v0.7.0")));
        assert_eq!(judge("0.7.0", 200, &reply("v0.7.0-rc.1")), Ok(Verdict::Latest { latest: "0.7.0-rc.1".into() }));
        assert_eq!(judge("0.6.0", 200, &reply("v0.7.0-rc.1")), Ok(newer("0.7.0-rc.1", "v0.7.0-rc.1")));
        assert!(Version::parse("1.2.3-").is_none());
    }

    #[test]
    fn malformed_replies() {
        for body in [
            "",
            "not json",
            "[]",
            "{",
            r#"{"tag_name":"v0.7.0"}"#,
            r#"{"html_url":"https://github.com/droidgren/clipjump-rs/releases/tag/v1.0.0"}"#,
            r#"{"tag_name":"seven","html_url":"https://github.com/droidgren/clipjump-rs/releases/tag/seven"}"#,
            r#"{"tag_name":"v1.2","html_url":"https://github.com/droidgren/clipjump-rs/releases/tag/v1.2"}"#,
            r#"{"tag_name":"v1.0.0","html_url":"https://example.com/droidgren/clipjump-rs/releases/tag/v1.0.0"}"#,
            r#"{"tag_name":"v1.0.0","html_url":"https://github.com/droidgren/clipjump-rs/releases/tag/v1.0.0""#,
            r#"{"tag_name":"v1.0.0" "html_url":"https://github.com/droidgren/clipjump-rs/releases/tag/v1.0.0"}x"#,
            r#"{"author":{"tag_name":"v1.0.0","html_url":"https://github.com/droidgren/clipjump-rs/releases/"}}"#,
        ] {
            assert_eq!(judge("0.6.0", 200, body), Err(strings::UPDATE_BAD_REPLY.into()), "{body}");
        }
    }

    #[test]
    fn http_errors() {
        assert_eq!(judge("0.6.0", 404, r#"{"message":"Not Found"}"#), Err(strings::UPDATE_NO_RELEASE.into()));
        assert_eq!(judge("0.6.0", 403, ""), Err(strings::UPDATE_RATE_LIMIT.into()));
        assert_eq!(judge("0.6.0", 500, ""), Err(strings::update_http_status(500)));
    }

    /// Asks GitHub for real (needs the network): `cargo test -- --ignored live_check --nocapture`.
    #[test]
    #[ignore]
    fn live_check() {
        let (status, body) = fetch(PATH).expect("fetch");
        println!("HTTP {status}, {} bytes", body.len());
        println!("as 0.0.1: {:?}", judge("0.0.1", status, &body));
        println!("as {}: {:?}", strings::VERSION, judge(strings::VERSION, status, &body));
        // A real release's reply, to check the parser on it.
        let (status, body) = fetch(w!("/repos/BurntSushi/ripgrep/releases/latest")).expect("fetch");
        let f = top_level_strings(&body).expect("parse");
        let get = |k: &str| f.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        println!("ripgrep: HTTP {status}, tag_name {:?}, html_url {:?}", get("tag_name"), get("html_url"));
    }

    #[test]
    fn strings_are_unescaped() {
        let f = top_level_strings(&reply("v1.0.0")).unwrap();
        let body = &f.iter().find(|(k, _)| k == "body").unwrap().1;
        assert_eq!(body, "Fixes \"quotes\" \\ and \u{e9} \u{1F600}");
        // Only the outer object's members.
        assert_eq!(f.iter().filter(|(k, _)| k == "tag_name").count(), 1);
        assert_eq!(f.iter().filter(|(k, _)| k == "html_url").count(), 1);
    }
}
