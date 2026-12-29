# Proposal

## Why

Players and Game Masters on macOS ARM, Windows 11, and Linux currently have to check GitHub Releases manually and reinstall new builds by hand, and browser-downloaded unsigned macOS builds trigger Gatekeeper quarantine warnings on every update. Now that `facund015/rpg-atelier` is public with automated 3-OS GitHub Releases, adding an Ed25519-signed one-click auto-updater from the Launcher removes manual update friction while also warning peers when host and client versions diverge.

## What Changes

- Publish an Ed25519-signed `latest.json` release manifest and detached `latest.json.sig` signature from `.github/workflows/release.yml` using a repository-managed `RELEASE_SIGNING_KEY` secret and a small Rust signing CLI example (`crates/atelier-net/examples/sign_release.rs`).
- Add an HTTPS update client (`crates/atelier-net/src/updater.rs`) that fetches `latest.json` and `latest.json.sig` from GitHub Releases' direct download URL, verifies the Ed25519 signature, enforces strict SemVer upgrade checks, checks HTTPS host and path allowlists, streams downloads with progress and cancellation, and verifies SHA-256 digests before touching the installed binary.
- Add per-OS install detection and atomic self-update/relaunch logic (`crates/atelier-app/src/updater_apply.rs`) covering macOS ARM `.tar.gz` `.app` bundle swaps (without `com.apple.quarantine`), Windows 11 NSIS silent reinstalls (`-setup.exe /S /RELAUNCH`) and portable `.zip` swaps, and Linux `$APPIMAGE`/`.tar.gz` atomic renames, with safe manual fallback on read-only or development (`target/`) paths.
- Add Launcher-only update controls (`Check for Updates`, non-blocking update banner, progress/cancel bar, `Skip`, and persisted `auto_check_updates` / `skipped_version` preferences in `DATA_DIR/update_prefs.json`) without interrupting active GM or player sessions.
- Extend `WireMessage::Hello` and `WireMessage::Welcome` in `crates/atelier-net/src/protocol.rs` with backward-compatible `#[serde(default)]` `client_version` and `host_version` fields and surface non-blocking version mismatch notices on lobby join.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-shell`: Add Ed25519-signed release update manifest publishing/verification and Launcher-only one-click self-update with per-OS atomic apply and safe manual fallback.
- `p2p-lobby`: Exchange optional `client_version` and `host_version` strings in the lobby `Hello`/`Welcome` handshake and surface a non-blocking mismatch warning when versions differ.

## Impact

- **Dependencies (`Cargo.toml`, `crates/atelier-net/Cargo.toml`, `crates/atelier-app/Cargo.toml`)**: Promote crates already present in `Cargo.lock` (`ed25519-dalek` `3`, `sha2` `0.11`, `base64` `0.22`, `semver` `1`) and reuse existing `reqwest` and `flate2`. No heavy crypto dependencies or WebView runtimes are added.
- **Networking & Signing (`crates/atelier-net`)**: New `src/updater.rs` module and `examples/sign_release.rs` CLI; backward-compatible optional fields on `WireMessage::Hello` and `WireMessage::Welcome` in `src/protocol.rs` and handshake wiring in `src/session.rs`.
- **Desktop Client (`crates/atelier-app`)**: New `src/updater_apply.rs` module; `UpdatePrefs` persistence, Launcher banner/controls, startup `.old` cleanup, and mismatch warning notice in `src/main.rs`.
- **Packaging & CI**: Add silent relaunch flag handling (`/RELAUNCH`) in `packaging/windows/installer.nsi`; generate and upload `latest.json` and `latest.json.sig` in `.github/workflows/release.yml`.
- **Out of Scope**: Apple Developer notarization, Windows Authenticode or Azure Trusted Signing, binary delta patches, forced background restarts during active lobbies, and auto-updating external compendium packs.
