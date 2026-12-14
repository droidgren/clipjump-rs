# Clipjump Rust

Clipjump Rust is an unofficial Rust port of Clipjump by Avi Aryan (https://github.com/aviaryan/Clipjump, http://clipjump.sourceforge.net). Not affiliated with or endorsed by the original author.

It is a clipboard manager for Windows 10 and 11: every copy is kept, and holding Ctrl while tapping V lets you pick which one to paste. It ships as one small exe with no installer and no runtime dependencies.

> **Status: pre-alpha (milestone M0).** The skeleton runs: tray icon, About, single instance, portable data folder, debug log. Clipboard capture and paste mode come in M1 and M2. See [PLAN.md](PLAN.md) for the design and roadmap.

## Running

Put `clipjump-rs.exe` in any folder and run it. An icon appears in the notification area; right-click it for the menu.

| Option | Effect |
|---|---|
| `--debug` | Write a log to `data\clipjump-rs.log`. |
| `--data <folder>` | Keep settings and data in `<folder>` instead of the default location. |

**Where data goes.** If the exe's folder is writable, or already contains `clipjump-rs.toml`, settings and data are kept next to the exe (portable mode). Otherwise they go to `%APPDATA%\clipjump-rs\`. About > "Show file locations" tells you which one is in use.

Only one instance runs per Windows session; starting it again tells you it is already running.

## Building

Requirements: Rust stable (`x86_64-pc-windows-msvc`) and the Visual Studio 2022 Build Tools with the C++ workload and a Windows 11 SDK.

```
cargo build --release
cargo test
```

The release exe is `target\release\clipjump-rs.exe`. The C runtime is linked statically (`.cargo/config.toml`), so no VC++ redistributable is needed.

The icon is drawn by `tools\make-icon.ps1` (System.Drawing); rerun it to regenerate `res\clipjump-rs.ico`. Manual checks per milestone are in [docs/manual-tests.md](docs/manual-tests.md).

## Size

Measured at M0 (2026-12-14) with Rust 1.100.1, MSVC 14.44 (VS 2022 Build Tools), `windows` 0.101, and the release profile in `Cargo.toml`: `opt-level="z"`, LTO, one codegen unit, `panic="abort"`, stripped, static CRT.

| Build | Size |
|---|---|
| `clipjump-rs.exe` at M0 (tray, About, single instance, portable paths, log; includes the 15 KB icon) | **272.5 KB** (279,040 B) |
| Probe baseline: an empty program with std and the static CRT | 201.0 KB (205,824 B) |
| Probe + SQLite through Windows' `winsqlite3.dll` (`LoadLibraryExW`, a 20-function table, a small insert/select workload) | +12.0 KB |
| Probe + the same workload on bundled SQLite (`libsqlite3-sys` 0.41, SQLite 3.55.0) | +1,098 KB |

So the default build uses the system `winsqlite3.dll` (3.53.4 on Windows 11 24H2) and the bundled engine is an opt-in fallback (`bundled-sqlite` feature, from M1). Most of the baseline is the Rust standard library and the static C runtime.

The release exe imports only system DLLs: `kernel32`, `user32`, `shell32`, `comctl32`, `ntdll`, `oleaut32` and the `api-ms-win-core-synch` API set (checked with `dumpbin /dependents`).

## License

Apache License 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). Clipjump Rust is a clean-room reimplementation and contains no code, text or assets from Clipjump or Clipjump-plus.
