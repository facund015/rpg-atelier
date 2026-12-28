# Proposal

## Why

Issue #109 (`DEC-001`, `DEC-014`) targets macOS ARM, Windows 11, and Linux, yet RPG Atelier currently lacks reproducible release packaging (portable archives and native installers), manual CI coverage of `--no-default-features` and zero-warning builds, and fixes for concrete Windows 11 and Linux runtime gaps found during platform audit:

- On Linux, `ddb_webview.rs` calls X11-only `WebViewBuilder::build(&window)` instead of GTK `build_gtk`, breaking Wayland sessions, and `.github/workflows/ci.yml` omits explicit `pkg-config` and `libdbus-1-dev` packages needed by `keyring`'s `dbus-secret-service` / `libdbus-sys` dependency.
- On Windows 11, release builds lack `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` and `CREATE_NO_WINDOW` on the `--ddb-login` subprocess spawn; WebView2 defaults to an executable-adjacent data directory that fails in read-only install locations; and Windows/Linux lack popup-triggered cookie polling and a `cookies_for_url` fallback.
- `SavedCampaignsStore::default_data_dir()` and `LruDiskCache::default_cache_dir()` do not filter empty environment variables (`LOCALAPPDATA`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`) or fall back to `APPDATA`/`USERPROFILE` on Windows, and `trim_picked_path_lines()` only trims trailing `/` instead of Windows `\`.

## What Changes

- Harden cross-platform data/cache directory resolution in `crates/atelier-core/src/campaigns.rs` and `crates/atelier-net/src/cache.rs`, and Windows path trimming in `crates/atelier-app/src/main.rs`, keeping existing macOS paths untouched.
- Harden Windows release GUI subsystem and `CREATE_NO_WINDOW` subprocess launch in `crates/atelier-app/src/main.rs`, and harden Windows/Linux sign-in WebView subprocess handling in `crates/atelier-app/src/ddb_webview.rs` (RAII per-session temporary `WebContext`, Linux `WindowExtUnix::default_vbox()` + `WebViewBuilderExtUnix::build_gtk` for Wayland and X11, non-macOS OAuth popup cookie polling, and `cookies_for_url` fallback).
- Add minimal Dark Atelier icon assets (`packaging/icons/rpg-atelier.png`, `packaging/icons/rpg-atelier.ico`) and reproducible packaging scripts and templates under `packaging/` producing both portable archives and native installers per OS:
  - Windows 11 (`x86_64-pc-windows-msvc`): NSIS `.exe` installer (`packaging/windows/installer.nsi`) and portable `.zip` (`packaging/package-windows.ps1`).
  - Linux (`x86_64-unknown-linux-gnu`): `.AppImage` (`appimagetool --appimage-extract-and-run`, `AppRun`, `.desktop`) and portable `.tar.gz` (`packaging/package-linux.sh`).
  - macOS ARM (`aarch64-apple-darwin`): `RPG Atelier.app`, native `hdiutil` `.dmg`, and portable `.tar.gz` (`packaging/macos/Info.plist.template`, `packaging/package-macos.sh`).
- Update `.github/workflows/ci.yml` and add `.github/workflows/release.yml`, both strictly `workflow_dispatch`-only (zero automatic push, pull request, or tag triggers to avoid runner charges): CI verifies `RUSTFLAGS="-D warnings"`, `cargo test --workspace`, and both default and `--no-default-features` builds on `ubuntu-latest`, `windows-latest`, and `macos-latest` (adding `pkg-config` and `libdbus-1-dev` on Linux); release builds `--release`, packages installers, portable archives, and `SHA256SUMS.txt`, uploads artifacts, and optionally publishes a GitHub Release.
- Add `docs/release-smoke-checklist.md` and update `README.md` with Windows 11, Linux, and macOS ARM build dependencies, packaging commands, keychain/WebView guidance, and the Issue #109 interactive smoke checklist.

## Capabilities

### New Capabilities
- None.

### Modified Capabilities
- `desktop-shell`: Add requirements covering reliable Windows 11 and Linux native sign-in WebView and OS data path resolution, plus manual-only cross-platform release packaging (portable archives and native installers) and CI verification across default and `--no-default-features` profiles.

## Impact

- Modified files: `crates/atelier-core/src/campaigns.rs`, `crates/atelier-net/src/cache.rs`, `crates/atelier-app/src/main.rs`, `crates/atelier-app/src/ddb_webview.rs`, `.github/workflows/ci.yml`, `README.md`.
- New files: `packaging/icons/rpg-atelier.png`, `packaging/icons/rpg-atelier.ico`, `packaging/windows/installer.nsi`, `packaging/package-windows.ps1`, `packaging/linux/rpg-atelier.desktop`, `packaging/linux/AppRun`, `packaging/package-linux.sh`, `packaging/macos/Info.plist.template`, `packaging/package-macos.sh`, `.github/workflows/release.yml`, `docs/release-smoke-checklist.md`.
- Dependencies: zero new Cargo runtime dependencies.
- Data & migration: zero macOS data directory changes or SQLite schema migrations.
- CI cost: strictly `workflow_dispatch`-only for both `ci.yml` and `release.yml`.
