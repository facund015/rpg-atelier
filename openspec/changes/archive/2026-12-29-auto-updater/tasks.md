# Tasks

## 1. Dependencies, Manifest Signing & Update Client (`atelier-net`)

- [x] 1.1 Promote `ed25519-dalek` (`3`), `sha2` (`0.11`), `base64` (`0.22`), and `semver` (`1`) in root `Cargo.toml` and `crates/atelier-net/Cargo.toml` (independent of `ddb-auth`), and add `semver`/`flate2` to `crates/atelier-app/Cargo.toml` as needed; verify `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features` succeeds.
- [x] 1.2 Implement `crates/atelier-net/src/updater.rs` (exported from `crates/atelier-net/src/lib.rs`) defining `UpdateManifest`, `PlatformAsset`, `UpdateTarget` (all 5 targets), `RELEASE_PUBLIC_KEY_B64`, HTTPS origin/path allowlist validation, `64 KiB`/`256 B`/`150 MiB` size bounds, Ed25519 signature verification over raw `latest.json` bytes, strict SemVer `>` comparison, and streaming/cancellable SHA-256 download into `.part` files; verify with unit tests covering valid manifests, tampered signatures, downgrades, HTTP/off-origin URLs, size mismatches, bad digests, cancel cleanup, and a loopback HTTP server test via `cargo test -p atelier-net updater::`.
- [x] 1.3 Add `crates/atelier-net/examples/sign_release.rs` supporting `keygen --private-out <path>` (mode `0600` on Unix, prints only the public key) and `manifest --bundle-dir <dir> --version <ver> --out-dir <dir>` (reads `RELEASE_SIGNING_KEY` from env, hashes all 5 release targets, writes `latest.json` and `latest.json.sig`); verify round-trip signing and verification via a test or CLI smoke check against synthetic temp files.

## 2. Release Workflow Integration

- [x] 2.1 Update `.github/workflows/release.yml` (`Combine Checksums & Publish`) to fail fast when `publish_release == true` and `secrets.RELEASE_SIGNING_KEY` is missing, generate `latest.json` and `latest.json.sig` via `sign_release`, and include both files in the uploaded release bundle and GitHub Release assets (keeping `workflow_dispatch`-only triggers); verify valid YAML and embedded bash syntax with `ruby -ryaml` and `bash -n`.

## 3. Per-OS Install Detection & Atomic Apply (`atelier-app`)

- [x] 3.1 Update `packaging/windows/installer.nsi` to parse `/RELAUNCH` on silent `/S` installs and launch `$INSTDIR\${APP_EXE}` on success; verify script structure and balanced macros cleanly.
- [x] 3.2 Implement `crates/atelier-app/src/updater_apply.rs` providing `InstallMode` detection (development `target/` guard, write-permission probe, macOS `.app` bundle detection, Windows `uninstall.exe` NSIS vs portable `.zip`, Linux `$APPIMAGE` vs `.tar.gz`), startup stale staging/ `.old` cleanup, detached macOS `.app` swap helper (with `.old` rollback and `open -n`), Windows NSIS `/S /RELAUNCH` and portable `.zip` `.exe.old` swap, and Linux atomic `rename` relaunch; verify detection, staging extraction, rollback, cleanup, and read-only fallback with unit tests via `cargo test -p atelier-app updater_apply::`.

## 4. Launcher Preferences & UI State Machine (`atelier-app`)

- [x] 4.1 Implement `UpdatePrefs` persistence (`DATA_DIR/update_prefs.json`, `auto_check_updates` default `true`, `skipped_version: Option<String>`) and the async Launcher update state machine (`Idle`, `Checking`, `UpToDate`, `Available`, `Downloading`, `Applying`, `ManualFallback`, `Error`), skipping auto-checks under `cfg!(test)` and hiding prompts during active campaigns or lobbies; add unit tests for preference round-trip/corruption fallback and Launcher UI state rendering (`Check for Updates`, banner, progress/cancel, `Skip`, manual fallback) via `cargo test -p atelier-app updater`.
- [x] 4.2 Document the Ed25519 signing/verification flow and `RELEASE_SIGNING_KEY` setup concisely in `README.md` (no private keys or secrets committed); verify links and formatting cleanly.

## 5. P2P Lobby Handshake Version Exchange

- [x] 5.1 Add backward-compatible `#[serde(default)] client_version: String` to `WireMessage::Hello` and `#[serde(default)] host_version: String` to `WireMessage::Welcome` in `crates/atelier-net/src/protocol.rs`, populate both with `env!("CARGO_PKG_VERSION")` in `crates/atelier-net/src/session.rs`, and surface non-blocking mismatch notices in `NetEvent` and `crates/atelier-app/src/main.rs` without disconnecting sessions; verify legacy deserialization (missing version fields) and differing-version warnings via `cargo test -p atelier-net protocol::` and `cargo test -p atelier-app`.

## 6. Integration Verification & Key Setup Checklist

- [x] 6.1 Run `RUSTFLAGS="-D warnings" cargo test --workspace`, `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features`, and `openspec validate "auto-updater" --strict`, confirming zero failures and zero warnings.
- [x] 6.2 Document exact one-time maintainer steps (run `sign_release keygen`, embed the public key in `RELEASE_PUBLIC_KEY_B64`, save `RELEASE_SIGNING_KEY` in GitHub Actions Secrets, and back up the private key offline) before cutting the first signed release (`v0.2.0`).

## Workflow follow-up

- Sync delta specs (`desktop-shell`, `p2p-lobby`), archive `auto-updater`, and open a PR onto `main` after implementation completes.
- Cut the first signed release (`v0.2.0`) once `RELEASE_SIGNING_KEY` is configured in repository secrets.
