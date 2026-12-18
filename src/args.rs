//! Command-line parsing (pure).

use std::ffi::OsString;
use std::path::PathBuf;

use crate::remote::{self, Channel, Command};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--debug`: write a log file.
    pub debug: bool,
    /// `--data <dir>`: overrides the portable / %APPDATA% choice.
    pub data_dir: Option<PathBuf>,
    /// `--list`: print the clips' metadata and exit.
    pub list: bool,
    /// `--exit`: ask the running copy to exit, wait for it, and exit.
    pub exit: bool,
    /// `--version`: print the version and build, and exit.
    pub version: bool,
    /// `--paste`, `--add`, `--channel`, `--clear` or `--clear-all`: a command
    /// for the running copy.
    pub remote: Option<Command>,
    /// `--after <pid>`: wait for that process to end before starting (the
    /// restart after Maintenance > Restore).
    pub after: Option<u32>,
}

impl Args {
    pub fn parse<I: IntoIterator<Item = OsString>>(args: I) -> Result<Args, String> {
        let mut out = Args::default();
        let mut it = args.into_iter();
        while let Some(arg) = it.next() {
            let s = arg.to_string_lossy();
            if s == "--debug" {
                out.debug = true;
            } else if s == "--list" {
                out.list = true;
            } else if s == "--exit" {
                out.exit = true;
            } else if s == "--version" {
                out.version = true;
            } else if let Some(cmd) = remote_command(&s, &mut it)? {
                if out.remote.is_some() {
                    return Err("Give one command at a time.".into());
                }
                out.remote = Some(cmd);
            } else if s == "--after" {
                let pid = it.next().ok_or("--after needs a process id")?;
                let pid = pid.to_string_lossy();
                out.after = Some(pid.parse().map_err(|_| format!("--after: {pid:?} isn't a process id"))?);
            } else if s == "--data" {
                let dir = it.next().ok_or("--data needs a folder")?;
                out.data_dir = Some(non_empty(dir.into())?);
            } else if let Some(dir) = s.strip_prefix("--data=") {
                out.data_dir = Some(non_empty(dir.into())?);
            } else {
                return Err(format!("Unknown option: {s}"));
            }
        }
        if out.remote.is_some() && (out.list || out.exit || out.version || out.data_dir.is_some()) {
            return Err(
                "A command for the running copy can't be given with --list, --exit, --version or --data.".into()
            );
        }
        Ok(out)
    }
}

/// True for the options of the commands to the running copy.
pub fn is_remote_option(s: &str) -> bool {
    matches!(s, "--paste" | "--add" | "--channel" | "--clear" | "--clear-all")
}

/// `--paste <channel> <n>`, `--add <text>` (`-` = stdin), `--channel <n>`,
/// `--clear <channel>`, `--clear-all <channel>`; Ok(None) for other options.
fn remote_command(opt: &str, it: &mut impl Iterator<Item = OsString>) -> Result<Option<Command>, String> {
    let mut next = |what: &str| -> Result<String, String> {
        it.next().map(|a| a.to_string_lossy().into_owned()).ok_or_else(|| format!("{opt} needs {what}"))
    };
    let channel =
        |s: String| Channel::parse(&s).ok_or_else(|| format!("{opt}: {s:?} isn't a channel number or \"active\""));
    Ok(Some(match opt {
        "--paste" => {
            let c = channel(next("a channel and a clip number")?)?;
            let n = next("a clip number after the channel")?;
            let n = remote::number(&n)
                .filter(|&n| n > 0)
                .ok_or_else(|| format!("--paste: {n:?} isn't a clip number (1 = the newest)"))?;
            Command::Paste { channel: c, n }
        }
        "--add" => {
            let t = next("a text, or - to read it from the input")?;
            Command::Add((t != "-").then_some(t))
        }
        "--channel" => {
            let c = next("a channel number")?;
            Command::SwitchTo(remote::number(&c).ok_or_else(|| format!("--channel: {c:?} isn't a channel number"))?)
        }
        "--clear" => Command::Clear { channel: channel(next("a channel")?)?, fixed_too: false },
        "--clear-all" => Command::Clear { channel: channel(next("a channel")?)?, fixed_too: true },
        _ => return Ok(None),
    }))
}

fn non_empty(p: PathBuf) -> Result<PathBuf, String> {
    if p.as_os_str().is_empty() { Err("--data needs a folder".into()) } else { Ok(p) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(v: &[&str]) -> Result<Args, String> {
        Args::parse(v.iter().map(OsString::from))
    }

    #[test]
    fn empty() {
        assert_eq!(parse(&[]).unwrap(), Args::default());
    }

    #[test]
    fn debug_and_data() {
        let a = parse(&["--debug", "--data", r"C:\x y"]).unwrap();
        assert!(a.debug);
        assert_eq!(a.data_dir, Some(PathBuf::from(r"C:\x y")));
        let b = parse(&["--data=rel", "--list"]).unwrap();
        assert_eq!(b.data_dir, Some(PathBuf::from("rel")));
        assert!(b.list && !b.debug && !b.exit);
        assert!(parse(&["--exit"]).unwrap().exit);
        assert_eq!(parse(&["--after", "1234", "--debug"]).unwrap().after, Some(1234));
        assert!(parse(&["--after", "x"]).is_err());
        assert!(parse(&["--after"]).is_err());
        let v = parse(&["--version"]).unwrap();
        assert!(v.version && !v.list && !v.exit);
    }

    #[test]
    fn remote_commands() {
        let r = |v: &[&str]| parse(v).map(|a| a.remote);
        assert_eq!(r(&["--paste", "0", "3"]), Ok(Some(Command::Paste { channel: Channel::Id(0), n: 3 })));
        assert_eq!(r(&["--paste", "active", "1"]), Ok(Some(Command::Paste { channel: Channel::Active, n: 1 })));
        assert_eq!(r(&["--add", "hi there"]), Ok(Some(Command::Add(Some("hi there".into())))));
        assert_eq!(r(&["--add", "-"]), Ok(Some(Command::Add(None))));
        assert_eq!(r(&["--channel", "2"]), Ok(Some(Command::SwitchTo(2))));
        assert_eq!(r(&["--clear", "1"]), Ok(Some(Command::Clear { channel: Channel::Id(1), fixed_too: false })));
        assert_eq!(
            r(&["--debug", "--clear-all", "active"]),
            Ok(Some(Command::Clear { channel: Channel::Active, fixed_too: true }))
        );
        assert_eq!(r(&["--debug"]), Ok(None));
        for bad in [
            &["--paste", "0"][..],
            &["--paste", "0", "0"],
            &["--paste", "x", "1"],
            &["--paste", "0", "-1"],
            &["--add"],
            &["--channel", "active"],
            &["--clear"],
            &["--channel", "1", "--channel", "2"],
            &["--paste", "0", "1", "--list"],
            &["--data", "x", "--add", "y"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn errors() {
        assert!(parse(&["--data"]).is_err());
        assert!(parse(&["--data="]).is_err());
        assert!(parse(&["--nope"]).is_err());
    }
}
