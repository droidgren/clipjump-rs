//! Command-line parsing (pure).

use std::ffi::OsString;
use std::path::PathBuf;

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
            } else if s == "--data" {
                let dir = it.next().ok_or("--data needs a folder")?;
                out.data_dir = Some(non_empty(dir.into())?);
            } else if let Some(dir) = s.strip_prefix("--data=") {
                out.data_dir = Some(non_empty(dir.into())?);
            } else {
                return Err(format!("Unknown option: {s}"));
            }
        }
        Ok(out)
    }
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
        let v = parse(&["--version"]).unwrap();
        assert!(v.version && !v.list && !v.exit);
    }

    #[test]
    fn errors() {
        assert!(parse(&["--data"]).is_err());
        assert!(parse(&["--data="]).is_err());
        assert!(parse(&["--nope"]).is_err());
    }
}
