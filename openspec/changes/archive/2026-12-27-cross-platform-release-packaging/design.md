# Design

## Context

See `proposal.md` for motivation and concrete platform gaps discovered during audit. Existing architecture keeps `eframe` (`egui` + `wgpu`) for the main VTT process and isolates third-party sign-in inside a short-lived `--ddb-login --profile <id>` subprocess under feature `ddb-webview` (`DEC-014`). Both `atelier-core` and `atelier-net` already resolve OS directories, `keyring` already enables `apple-native`, `windows-native`, and `sync-secret-service`, and `.github/workflows/ci.yml` is already `workflow_dispatch`-only.

## Goals / Non-Goals

**Goals:**
- Ensure clean, zero-warning Windows 11 (`x86_64-pc-windows-msvc`), Linux (`x86_64-unknown-linux-gnu`), and macOS ARM (`aarch64-apple-darwin`) builds for both default features and `--no-default-features`.
- Fix concrete Windows 11 and Linux WebView subprocess, console window, and OS path edge cases without altering macOS data paths or behavior.
- Emit both portable archives and native installers per platform plus `SHA256SUMS.txt` from reproducible scripts and a manual `workflow_dispatch` release workflow.
- Document build dependencies, packaging commands, and the Issue #109 interactive smoke checklist.

**Non-Goals:**
- Automatic CI triggers on push, pull requests, or git tags (explicitly avoided to prevent runner charges).
- Apple Developer ID notarization or Windows EV Authenticode code signing certificates (unsigned builds with documented user expectations; local macOS signing stays in `README.md`).
- Running interactive Windows 11 or Linux GUI smoke tests directly from macOS; those require user-triggered CI and target OS runs.
- Adding new Cargo runtime dependencies or changing SQLite schemas.

## Decisions

1. **Windows GUI subsystem and console-free subprocess spawn**
   - Add `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in `crates/atelier-app/src/main.rs` so release launches never open an empty console window behind the VTT window.
   - Apply `std::os::windows::process::CommandExt::creation_flags(CREATE_NO_WINDOW)` when spawning `--ddb-login` from the parent process.
   - Rationale: `.output()` still captures piped stdout (`ok`, `cancelled`, `error: ...`) cleanly under `CREATE_NO_WINDOW`, matching the existing pattern in `run_windows_picker_powershell`.
   - Alternative considered: keeping the console subsystem for `--ddb-login` debugging. Rejected because end users see a flashing console window on every login attempt.

2. **Isolated `WebContext` and GTK/Wayland embedding in `ddb_webview.rs`**
   - On Windows and Linux, create a unique temporary directory per sign-in attempt, pass it into `WebContext::new(Some(temp_dir))`, build via `WebViewBuilder::new_with_web_context`, and remove the directory via an RAII guard on drop.
   - Rationale: On Windows, WebView2 defaults to `<exe>.WebView2` beside the executable, which fails under read-only install directories such as `C:\Program Files\RPG Atelier\`. A per-session temp directory works everywhere and guarantees no stale session state remains on disk.
   - On Linux, construct the WebView with `tao::platform::unix::WindowExtUnix::default_vbox()` and `wry::WebViewBuilderExtUnix::build_gtk(vbox)` instead of raw `build(&window)`.
   - Rationale: `wry` 0.57 `WebViewBuilder::build(&window)` only supports X11 on Linux, whereas `build_gtk` works on both Wayland and X11.
   - On non-macOS targets, call `schedule_delayed_cookie_checks` when a new window/popup is requested and add a `cookies_for_url("https://www.dndbeyond.com/")` fallback inside `read_cobalt_cookie` when `webview.cookies()` returns empty or errors.
   - Rationale: Avoids missing `CobaltSession` if an OAuth popup completes asynchronously or if a backend returns cookies more reliably per URL.

3. **Empty-environment-safe OS data/cache resolution and Windows path trimming**
   - Filter empty values (`!v.is_empty()`) in `SavedCampaignsStore::default_data_dir()` and `LruDiskCache::default_cache_dir()`.
   - On Windows (`cfg(target_os = "windows")`), resolve `default_data_dir()` via `LOCALAPPDATA` -> `APPDATA` -> `USERPROFILE\AppData\Local` -> `std::env::temp_dir()`, and `default_cache_dir()` via `LOCALAPPDATA` -> `USERPROFILE\AppData\Local` -> `std::env::temp_dir()`.
   - On non-Windows targets (keeping existing macOS behavior completely intact), preserve `XDG_DATA_HOME` -> `HOME/.local/share` -> `temp_dir` for data and `XDG_CACHE_HOME` -> `HOME/.cache` -> `temp_dir` for cache.
   - Update `trim_picked_path_lines()` to trim trailing `/` and `\` while preserving Windows drive roots like `C:\` and POSIX `/`.
   - Rationale: Prevents blank env vars from creating relative `./rpg-atelier` directories and stops Windows drive-root corruption while keeping zero migration risk on macOS.

4. **Per-platform native installer and portable archive tooling**
   - Generate minimal, clean-room Dark Atelier icon assets (`packaging/icons/rpg-atelier.png` at 512x512 and multi-size `packaging/icons/rpg-atelier.ico`) matching the existing obsidian slate and warm brass theme.
   - **Windows 11**: `packaging/package-windows.ps1` emits a portable `.zip` and runs `makensis` (preinstalled on `windows-latest`) on `packaging/windows/installer.nsi`, defaulting to per-user `$LOCALAPPDATA\Programs\RPG Atelier` with Start Menu shortcut, optional Desktop shortcut, and uninstaller. Alternative considered: WiX MSI. Rejected because NSIS is preinstalled on GitHub Actions `windows-latest`, needs less XML boilerplate, and handles per-user installs cleanly without admin elevation.
   - **Linux**: `packaging/package-linux.sh` emits a portable `.tar.gz` (binary, `.desktop`, icon, README) and builds an `.AppImage` using `AppRun`, `.desktop`, and `appimagetool --appimage-extract-and-run` (avoiding FUSE dependency in CI). System GPU drivers, GTK3, and WebKitGTK remain external to preserve host distro compatibility.
   - **macOS ARM**: `packaging/package-macos.sh` assembles `RPG Atelier.app` using `packaging/macos/Info.plist.template`, builds `AppIcon.icns` via native `sips` and `iconutil`, emits a `.tar.gz` of the `.app`, and produces a compressed `.dmg` via native `hdiutil`.
   - All packaging scripts compute SHA-256 hashes (contributing to `SHA256SUMS.txt` in `release.yml`).

5. **Manual-only CI and Release GitHub Actions workflows**
   - Keep `on: workflow_dispatch:` exclusively in both `.github/workflows/ci.yml` and `.github/workflows/release.yml` (no `push`, `pull_request`, or `tags` triggers).
   - Add `pkg-config` and `libdbus-1-dev` to Linux runner apt installs alongside existing GTK3/WebKitGTK/X11/Wayland dev libraries so `keyring`'s `libdbus-sys` builds reliably.
   - In `ci.yml`, set `RUSTFLAGS: "-D warnings"`, run `cargo test --workspace`, `cargo build --workspace`, and `cargo check --workspace --no-default-features` across `ubuntu-latest`, `windows-latest`, and `macos-latest`.
   - In `release.yml`, accept optional `version` (defaulting to `Cargo.toml` package version) and `publish_release` boolean inputs, run the release build and OS packaging script on each matrix runner, aggregate `SHA256SUMS.txt`, upload artifacts, and publish a GitHub Release only when `publish_release` is true.

## Risks / Trade-offs

- [Unsigned Windows/macOS binaries trigger SmartScreen / Gatekeeper prompts] → Document expected behavior and optional local signing commands in `README.md` and `docs/release-smoke-checklist.md`; keep signing secrets out of scope until public release certs exist.
- [Linux AppImage does not bundle WebKitGTK or GPU drivers] → Avoids huge fragile bundles and Mesa conflicts, but users still need system `libwebkit2gtk-4.1` for `--ddb-login` (fallback cookie paste and offline/JSON import still work without WebKitGTK).
- [macOS cannot execute Windows 11 or Linux GUI binaries locally] → Rely on unit tests locally plus user-triggered `workflow_dispatch` CI/release runs and the documented interactive smoke checklist on real Windows 11 and Linux machines before closing Issue #109.
- [Non-macOS `wry` cookie API quirks may surface only on real WebView2/WebKitGTK] → Mitigated with `cookies_for_url` fallback, popup-triggered delayed checks, and keeping the existing paste-cookie fallback intact.
- [`appimagetool` continuous release download URL could change or fail transiently] → Keep portable `.tar.gz` alongside `.AppImage` and allow overriding `APPIMAGETOOL` path in `package-linux.sh`.
