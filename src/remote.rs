//! The command line to the running copy (PLAN.md §3 v0.9): `--paste`,
//! `--add`, `--channel`, `--clear` and `--clear-all` are sent to its window
//! as `WM_COPYDATA`, and its answer is the exit code.
//!
//! The data is UTF-16: the command's name and its arguments, each ended by a
//! NUL. `dwData` is a magic number with a version, and the window answers
//! with `REPLY_BASE` plus the code, so an older copy that doesn't know the
//! message (and answers 0) isn't taken for success.
//!
//! There is no message-filter exception for `WM_COPYDATA`: a process at a
//! lower integrity level can't send it, and neither can one without UI access
//! to the all-users copy, which has it (it could otherwise borrow that copy's
//! UI access to type into administrator windows).

use std::time::Duration;

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA};
use windows::core::PCWSTR;

use crate::app::CLASS_NAME;

/// `COPYDATASTRUCT::dwData` of a command: "CJR" and version 1.
pub const MAGIC: usize = 0x434A_5201;
/// The window answers `REPLY_BASE + code`.
pub const REPLY_BASE: isize = 0x434A_0000;

/// Exit codes (README, "Command line").
pub const OK: i32 = 0;
/// Clipjump Rust isn't running, or can't be reached.
pub const NOT_RUNNING: i32 = 1;
pub const BAD_ARGS: i32 = 2;
/// No such channel or clip.
pub const NOT_FOUND: i32 = 3;
/// Not now: disabled, paste mode or a prompt open, or busy.
pub const NOT_NOW: i32 = 4;
/// The clipboard or the database failed.
pub const FAILED: i32 = 5;

/// How long the client waits for the answer.
const TIMEOUT: Duration = Duration::from_secs(5);

/// A channel named on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Active,
    Id(u32),
}

impl Channel {
    pub fn parse(s: &str) -> Option<Channel> {
        if s.trim().eq_ignore_ascii_case("active") {
            return Some(Channel::Active);
        }
        number(s).map(Channel::Id)
    }
}

impl std::fmt::Display for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Channel::Active => f.write_str("active"),
            Channel::Id(n) => write!(f, "{n}"),
        }
    }
}

/// A whole number without a sign, at most 999,999.
pub fn number(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.is_empty() || s.len() > 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Paste clip `n` (1 = newest, as paste mode counts) of `channel`.
    Paste { channel: Channel, n: u32 },
    /// Store this text as a clip in the active channel. None: read it from
    /// stdin first (`--add -`); never sent so.
    Add(Option<String>),
    /// Make this channel the active one (one past the last makes it).
    SwitchTo(u32),
    /// Delete the clips of `channel` that aren't fixed, or with `fixed_too`
    /// every clip.
    Clear { channel: Channel, fixed_too: bool },
}

impl Command {
    /// What the log says: the command and its numbers, never the text.
    pub fn describe(&self) -> String {
        match self {
            Command::Paste { channel, n } => format!("paste clip {n} of channel {channel}"),
            Command::Add(t) => format!("add a text of {} characters", t.as_deref().map_or(0, |t| t.chars().count())),
            Command::SwitchTo(c) => format!("switch to channel {c}"),
            Command::Clear { channel, fixed_too } => {
                format!("clear channel {channel}{}", if *fixed_too { ", fixed clips too" } else { "" })
            }
        }
    }
}

/// The data of `cmd`, as UTF-16 with NULs.
pub fn encode(cmd: &Command) -> Vec<u16> {
    let parts: Vec<String> = match cmd {
        Command::Paste { channel, n } => vec!["paste".into(), channel.to_string(), n.to_string()],
        Command::Add(t) => vec!["add".into(), t.clone().unwrap_or_default()],
        Command::SwitchTo(c) => vec!["channel".into(), c.to_string()],
        Command::Clear { channel, fixed_too } => {
            vec![if *fixed_too { "clear-all" } else { "clear" }.into(), channel.to_string()]
        }
    };
    let mut out = Vec::new();
    for p in parts {
        out.extend(p.encode_utf16());
        out.push(0);
    }
    out
}

/// The command in `data`; None if it isn't one.
pub fn decode(data: &[u16]) -> Option<Command> {
    let text = String::from_utf16(data).ok()?;
    let mut parts: Vec<&str> = text.split('\0').collect();
    // Each part ends with a NUL, so the last split is empty.
    if parts.pop() != Some("") {
        return None;
    }
    match parts[..] {
        ["paste", c, n] => Some(Command::Paste { channel: Channel::parse(c)?, n: number(n).filter(|&n| n > 0)? }),
        ["add", t] => Some(Command::Add(Some(t.to_string()))),
        ["channel", c] => Some(Command::SwitchTo(number(c)?)),
        ["clear", c] => Some(Command::Clear { channel: Channel::parse(c)?, fixed_too: false }),
        ["clear-all", c] => Some(Command::Clear { channel: Channel::parse(c)?, fixed_too: true }),
        _ => None,
    }
}

/// The exit code in the window's answer; None if it isn't one of ours.
pub fn code_of(reply: isize) -> Option<i32> {
    let code = reply.checked_sub(REPLY_BASE)?;
    (0..=FAILED as isize).contains(&code).then_some(code as i32)
}

/// Sends `cmd` (with its text read) to the running copy. Returns the exit
/// code and, for any code but 0, what to tell the user.
pub fn send(cmd: &Command) -> (i32, Option<String>) {
    let data = encode(cmd);
    let Ok(hwnd) = (unsafe { FindWindowW(CLASS_NAME, PCWSTR::null()) }) else {
        return (NOT_RUNNING, Some("Clipjump Rust isn't running.".into()));
    };
    let cds = COPYDATASTRUCT { dwData: MAGIC, cbData: (data.len() * 2) as u32, lpData: data.as_ptr() as *mut _ };
    let mut reply = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&cds as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            TIMEOUT.as_millis() as u32,
            Some(&mut reply),
        )
    };
    if sent.0 == 0 {
        let e = unsafe { GetLastError() };
        let text = if e == ERROR_ACCESS_DENIED {
            "Clipjump Rust is running with UI access (installed for all users) or as administrator, so it takes \
             commands only from a program at its level. Start this command through the shell, such as \
             Start-Process -Wait in PowerShell or start /wait in cmd."
                .to_string()
        } else {
            format!("Clipjump Rust didn't answer ({}).", windows::core::Error::from(e).message())
        };
        return (NOT_RUNNING, Some(text));
    }
    match code_of(reply as isize) {
        Some(OK) => (OK, None),
        Some(code) => (code, Some(failure_text(cmd, code))),
        None => (NOT_RUNNING, Some("The Clipjump Rust that is running is too old for this command.".into())),
    }
}

/// What a failed command tells the user.
pub fn failure_text(cmd: &Command, code: i32) -> String {
    match (code, cmd) {
        (NOT_FOUND, Command::Paste { channel: Channel::Active, n }) => format!("The active channel has no clip {n}."),
        (NOT_FOUND, Command::Paste { channel: Channel::Id(c), n }) => {
            format!("There is no channel {c}, or it has no clip {n}.")
        }
        (NOT_FOUND, Command::SwitchTo(c)) => {
            format!("There is no channel {c}: the next new channel is one past the last.")
        }
        (NOT_FOUND, _) => "There is no such channel.".into(),
        (NOT_NOW, _) => "Not now: Clipjump Rust is disabled, or paste mode or a question is open.".into(),
        (BAD_ARGS, _) => "Clipjump Rust didn't understand the command.".into(),
        _ => "It failed; Clipjump Rust's --debug log says why.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let cmds = [
            Command::Paste { channel: Channel::Id(2), n: 7 },
            Command::Paste { channel: Channel::Active, n: 1 },
            Command::Add(Some("two\r\nlines\twith äö 🙂".into())),
            Command::Add(Some(String::new())),
            Command::SwitchTo(0),
            Command::Clear { channel: Channel::Id(1), fixed_too: false },
            Command::Clear { channel: Channel::Active, fixed_too: true },
        ];
        for c in cmds {
            assert_eq!(decode(&encode(&c)), Some(c.clone()), "{c:?}");
        }
    }

    #[test]
    fn rejects_what_isnt_a_command() {
        let enc = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        for bad in [
            "",
            "paste\0",
            "paste\x001\0",
            "paste\x001\x000\0",
            "paste\x00x\x001\0",
            "paste\x001\x001",
            "channel\0active\0",
            "clear\0-1\0",
            "nope\x001\0",
            "add\0a\0b\0",
        ] {
            assert_eq!(decode(&enc(bad)), None, "{bad:?}");
        }
        // Not UTF-16.
        assert_eq!(decode(&[0xD800, 0]), None);
        // A NUL inside the text can't be sent; it would split it.
        assert_eq!(decode(&encode(&Command::Add(Some("a\0b".into())))), None);
    }

    #[test]
    fn channels_and_numbers() {
        assert_eq!(Channel::parse("Active"), Some(Channel::Active));
        assert_eq!(Channel::parse(" 12 "), Some(Channel::Id(12)));
        assert_eq!(Channel::parse("+1"), None);
        assert_eq!(number("0"), Some(0));
        assert_eq!(number("1000000"), None);
        assert_eq!(number(""), None);
    }

    #[test]
    fn replies() {
        assert_eq!(code_of(REPLY_BASE), Some(OK));
        assert_eq!(code_of(REPLY_BASE + 5), Some(FAILED));
        assert_eq!(code_of(REPLY_BASE + 6), None);
        // An older copy answers 0 to a message it doesn't know.
        assert_eq!(code_of(0), None);
        assert_eq!(code_of(isize::MIN), None);
    }

    #[test]
    fn the_log_line_has_no_text() {
        let d = Command::Add(Some("secret".into())).describe();
        assert!(!d.contains("secret"));
        assert_eq!(d, "add a text of 6 characters");
    }
}
