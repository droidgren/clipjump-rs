//! Embeds the icon, manifest and version resource, and sets `CJRS_COMMIT`.
//!
//! The .rc and manifest are templates in `res/`. The version comes from
//! Cargo.toml so it is set in one place only.
//!
//! `CJRS_COMMIT` (About's details, `--version`) is the commit the exe is built
//! from: GitHub Actions' `GITHUB_SHA`, else `git rev-parse --short HEAD` with
//! "-dirty" if tracked files have changes, else "unknown".

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res = manifest_dir.join("res");

    println!("cargo:rustc-env=CJRS_COMMIT={}", commit(&manifest_dir));

    for f in ["clipjump-rs.rc.in", "clipjump-rs.exe.manifest", "clipjump-rs.ico"] {
        println!("cargo:rerun-if-changed=res/{f}");
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let num = |k: &str| env::var(k).unwrap().parse::<u16>().unwrap();
    let (major, minor, patch) =
        (num("CARGO_PKG_VERSION_MAJOR"), num("CARGO_PKG_VERSION_MINOR"), num("CARGO_PKG_VERSION_PATCH"));
    let prerelease = !env::var("CARGO_PKG_VERSION_PRE").unwrap().is_empty();

    // The installed variant (PLAN.md §3 v0.6): UI access lets paste mode work
    // in programs running as administrator. Windows starts such an exe only if
    // it is signed and in a protected folder such as Program Files.
    let ui_access = env::var_os("CARGO_FEATURE_UIACCESS").is_some();

    let manifest = read(&res.join("clipjump-rs.exe.manifest"))
        .replace("@VERSION4@", &format!("{major}.{minor}.{patch}.0"))
        .replace("@UIACCESS@", if ui_access { "true" } else { "false" });
    let manifest_out = out_dir.join("clipjump-rs.exe.manifest");
    fs::write(&manifest_out, manifest).unwrap();

    let rc = read(&res.join("clipjump-rs.rc.in"))
        .replace("@ICON@", &rc_path(&res.join("clipjump-rs.ico")))
        .replace("@MANIFEST@", &rc_path(&manifest_out))
        .replace("@VERSION_COMMAS@", &format!("{major},{minor},{patch},0"))
        // VS_FF_PRERELEASE
        .replace("@FILEFLAGS@", if prerelease { "0x2L" } else { "0x0L" })
        .replace("@VARIANT@", if ui_access { " (installed, UI access)" } else { "" })
        .replace("@VERSION@", &version);
    let rc_out = out_dir.join("clipjump-rs.rc");
    fs::write(&rc_out, rc).unwrap();

    embed_resource::compile(&rc_out, embed_resource::NONE).manifest_required().unwrap();
}

/// The commit being built (see the top of this file).
fn commit(dir: &Path) -> String {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    if let Ok(sha) = env::var("GITHUB_SHA")
        && sha.len() >= 7
        && sha.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return sha[..7].to_string();
    }
    // Rebuild when HEAD moves: a new commit or another branch.
    let git = dir.join(".git");
    if git.is_dir() {
        println!("cargo:rerun-if-changed=.git/HEAD");
        println!("cargo:rerun-if-changed=.git/packed-refs");
        if let Ok(head) = fs::read_to_string(git.join("HEAD"))
            && let Some(r) = head.trim().strip_prefix("ref: ")
        {
            println!("cargo:rerun-if-changed=.git/{r}");
        }
    }
    let run = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    match run(&["rev-parse", "--short=7", "HEAD"]) {
        Some(sha) if !sha.is_empty() => {
            let dirty = run(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
            if dirty { format!("{sha}-dirty") } else { sha }
        }
        _ => "unknown".into(),
    }
}

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// rc.exe string literals treat backslash as an escape; forward slashes work as path separators.
fn rc_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}
