# Tasks

## 1. Cross-Platform Paths and Windows Console Hardening

- [x] 1.1 Update `SavedCampaignsStore::default_data_dir()` in `crates/atelier-core/src/campaigns.rs` and `LruDiskCache::default_cache_dir()` in `crates/atelier-net/src/cache.rs` to ignore empty environment variables, add Windows `LOCALAPPDATA` / `APPDATA` / `USERPROFILE\AppData\Local` / `temp_dir` fallback resolution, and preserve existing macOS paths. Add unit tests covering empty and set environment variables and verify with `cargo test -p atelier-core campaigns` and `cargo test -p atelier-net cache`.
- [x] 1.2 Add `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` and `CREATE_NO_WINDOW` on the `--ddb-login` subprocess spawn in `crates/atelier-app/src/main.rs`, and update `trim_picked_path_lines()` to trim trailing `/` and `\` while preserving Windows drive roots (`C:\`) and POSIX `/`. Add unit tests for `trim_picked_path_lines()` and verify with `cargo test -p atelier-app trim_picked_path_lines`.

## 2. Windows and Linux Sign-In WebView Subprocess

- [x] 2.1 Update `crates/atelier-app/src/ddb_webview.rs` to use an RAII per-session temporary `WebContext` directory on Windows and Linux, embed via `WindowExtUnix::default_vbox()` and `WebViewBuilderExtUnix::build_gtk` on Linux (supporting Wayland and X11), trigger `schedule_delayed_cookie_checks` on non-macOS OAuth popups, and add a `cookies_for_url("https://www.dndbeyond.com/")` fallback inside `read_cobalt_cookie`. Verify with `cargo test -p atelier-app ddb_webview` and `cargo check --workspace --no-default-features`.

## 3. Icons and Per-OS Packaging Scripts

- [x] 3.1 Add minimal Dark Atelier icon assets (`packaging/icons/rpg-atelier.png` at 512x512 and multi-size `packaging/icons/rpg-atelier.ico`) matching the obsidian slate and warm brass theme, and verify both files exist and decode cleanly.
- [x] 3.2 Add per-platform packaging scripts and installer templates: `packaging/windows/installer.nsi` + `packaging/package-windows.ps1` (NSIS `.exe` and portable `.zip`), `packaging/linux/rpg-atelier.desktop` + `packaging/linux/AppRun` + `packaging/package-linux.sh` (`.AppImage` via `appimagetool --appimage-extract-and-run` and portable `.tar.gz`), and `packaging/macos/Info.plist.template` + `packaging/package-macos.sh` (`RPG Atelier.app`, `hdiutil` `.dmg`, and portable `.tar.gz`). Verify syntax with `sh -n` / `bash -n` on shell scripts and execute `packaging/package-macos.sh` locally on macOS ARM to confirm `.app`, `.dmg`, and `.tar.gz` output plus SHA-256 checksums.

## 4. Manual CI/Release Workflows and Documentation

- [x] 4.1 Update `.github/workflows/ci.yml` (staying strictly `workflow_dispatch`-only) to install `pkg-config` and `libdbus-1-dev` on Linux, set `RUSTFLAGS: "-D warnings"`, run `cargo test --workspace`, `cargo build --workspace`, and `cargo check --workspace --no-default-features` across `ubuntu-latest`, `windows-latest`, and `macos-latest`. Add `.github/workflows/release.yml` (strictly `workflow_dispatch`-only with optional `version` and `publish_release` inputs) to build `--release`, package installers and portable archives, generate `SHA256SUMS.txt`, upload artifacts, and optionally publish a GitHub Release. Validate both YAML files parse cleanly.
- [x] 4.2 Add `docs/release-smoke-checklist.md` covering the Issue #109 interactive smoke checks (OS directories, keychain + `Retry Keychain`, `--ddb-login` subprocess isolation, campaign creation, P2P lobby host/join, multi-map scenes, v2 compendium import/apply, fused target selector) and update `README.md` with macOS ARM, Windows 11, and Linux build dependencies, packaging commands, and unsigned-binary notes.
- [x] 4.3 Run local verification: `RUSTFLAGS="-D warnings" cargo test --workspace`, `RUSTFLAGS="-D warnings" cargo build --workspace --release`, `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features`, and `openspec validate "cross-platform-release-packaging" --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Push the branch and manually trigger `.github/workflows/ci.yml` and `.github/workflows/release.yml` via `workflow_dispatch` to verify Linux (`ubuntu-latest`) and Windows 11 (`windows-latest`) builds, tests, and generated installers/archives.
- Run the interactive smoke checklist in `docs/release-smoke-checklist.md` on real Windows 11 and Linux hardware before closing Issue #109.
- Sync delta specs to `openspec/specs/desktop-shell/spec.md`, archive `cross-platform-release-packaging`, and open a PR onto `main`.
