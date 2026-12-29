# Design

## Context

See `proposal.md` for motivation and scope. Current codebase state:
- `facund015/rpg-atelier` is public under `AGPL-3.0-or-later`, with `workflow_dispatch`-only 3-OS release packaging in `.github/workflows/release.yml` publishing macOS ARM (`.dmg`, `.tar.gz`), Windows 11 (`-setup.exe`, `.zip`), Linux (`x86_64` `.AppImage`, `.tar.gz`), and `SHA256SUMS.txt`.
- `Cargo.lock` already includes `ed25519-dalek` (`3.0.0`), `sha2` (`0.11.1`), `base64` (`0.22.1`), `semver` (`1.0.28`), `reqwest` (`0.13`, `rustls`), and `flate2` (`1`). `atelier-core` has an internal pure-Rust `ZipArchive` helper inside `compendium.rs`, while `tar` is not yet in `Cargo.lock`.
- `atelier-net::protocol::WireMessage::{Hello, Welcome}` (`crates/atelier-net/src/protocol.rs`) currently carry `nickname`/`accent_color` and `snapshot`/`peers`/`active_assets`/`token_assets` without version metadata.
- `atelier-app` stores user-local settings under `SavedCampaignsStore::default_data_dir()` (e.g., `user_profiles.json`, `saved_lobbies.json`). The Launcher is rendered by `AtelierApp::render_launcher` (`crates/atelier-app/src/main.rs`).

## Goals / Non-Goals

**Goals:**
- Provide cryptographically authenticated (`Ed25519` + `SHA-256`) one-click updates from GitHub Releases without relying on GitHub's rate-limited REST API.
- Reuse existing `Cargo.lock` crypto/parsing crates and avoid adding any WebView runtime or external updater daemon.
- Keep P2P lobby handshakes backward-compatible with `v0.1.0` peers.
- Make every verification, manifest parsing, fallback, and apply path testable offline via loopback HTTP servers and temporary directories.

**Non-Goals:**
- Paid OS code signing/notarization (Apple Developer ID, Windows Azure Trusted Signing / Authenticode).
- Delta binary patching or background auto-restart while a campaign or lobby is active.
- Updating external JSON compendium packs.

## Decisions

### 1. Release feed format (`latest.json` v1) and detached Ed25519 signature
- Publish two extra files at the root of every GitHub Release: `latest.json` and `latest.json.sig` (base64-encoded 64-byte raw Ed25519 signature over the exact raw bytes of `latest.json`).
- Clients fetch directly from:
  - `https://github.com/facund015/rpg-atelier/releases/latest/download/latest.json`
  - `https://github.com/facund015/rpg-atelier/releases/latest/download/latest.json.sig`
  This avoids the unauthenticated 60 req/hr GitHub REST API rate limit and follows GitHub's HTTPS redirect to the release asset CDN cleanly.
- Schema:
  ```json
  {
    "schema_version": 1,
    "version": "0.2.0",
    "tag": "v0.2.0",
    "published_at": "2026-12-29T00:00:00Z",
    "release_url": "https://github.com/facund015/rpg-atelier/releases/tag/v0.2.0",
    "platforms": {
      "macos-aarch64": {
        "url": "https://github.com/facund015/rpg-atelier/releases/download/v0.2.0/rpg-atelier-0.2.0-macos-aarch64.tar.gz",
        "sha256": "<64 lowercase hex>",
        "size": 19317558
      },
      "windows-x86_64-installer": { "url": "...", "sha256": "...", "size": 0 },
      "windows-x86_64-portable":  { "url": "...", "sha256": "...", "size": 0 },
      "linux-x86_64-appimage":    { "url": "...", "sha256": "...", "size": 0 },
      "linux-x86_64-portable":    { "url": "...", "sha256": "...", "size": 0 }
    }
  }
  ```
- **Signing CLI**: Add `crates/atelier-net/examples/sign_release.rs` with two subcommands:
  - `keygen`: generates a fresh Ed25519 keypair, printing only the base64 public key and writing the base64 32-byte seed to a specified `--private-out` path (mode `0600` on Unix) so the secret never leaks to stdout.
  - `manifest`: reads `release-bundle/` artifacts, computes SHA-256 + byte size, writes `latest.json`, reads `RELEASE_SIGNING_KEY` from env, and writes `latest.json.sig`.
- **CI integration (`.github/workflows/release.yml`)**: When `publish_release == true`, fail fast if `secrets.RELEASE_SIGNING_KEY` is missing; run `cargo run --release -p atelier-net --example sign_release -- manifest ...` (or compile once on Linux before publishing) and include `latest.json` and `latest.json.sig` in the uploaded GitHub Release assets.
- **Alternative considered**: Fetching GitHub REST API `/releases/latest` and trusting `SHA256SUMS.txt` without Ed25519. Rejected because the REST API is rate-limited at 60 req/hr/IP and unsigned checksums provide no cryptographic authenticity if an asset mirror or account token is compromised.

### 2. Verification pipeline and trust boundaries (`crates/atelier-net/src/updater.rs`)
- Embed `pub const RELEASE_PUBLIC_KEY_B64: &str` in `updater.rs`. (Initial implementation uses a compile-time constant populated when the maintainer runs `keygen` and sets `RELEASE_SIGNING_KEY`.)
- Keep updater independent of `ddb-auth` so both default and `--no-default-features` builds support auto-updates.
- Enforce strict bounds and validation before parsing or executing anything:
  - HTTPS-only URLs (allow plain `http://127.0.0.1` / `localhost` strictly in unit tests via injected `FeedConfig`).
  - Asset URL allowlist: `https://github.com/facund015/rpg-atelier/releases/download/<tag>/<filename>` (no userinfo, no custom port, no `..`, must match the manifest's `tag`).
  - `release_url` allowlist: `https://github.com/facund015/rpg-atelier/releases/tag/<tag>`.
  - Size caps: `latest.json <= 64 KiB`, `latest.json.sig <= 256 bytes`, downloaded binary archive/installer `<= 150 MiB`.
  - Verify Ed25519 signature over the exact raw bytes of `latest.json` before trusting any field.
  - Parse `version` and `CARGO_PKG_VERSION` with `semver::Version`; treat as update only when `remote > current` (rejects equal versions and downgrades).
  - Stream asset download via `reqwest` into `<download_dir>/<filename>.part`, hashing incrementally with `sha2::Sha256` and checking an `AtomicBool` cancel token between chunks. Verify exact `size` and `sha256` before renaming `.part` to the verified file; delete `.part` on any error or cancel.
- **Alternative considered**: `self_update` crate. Rejected because pulling in an external updater crate adds redundant HTTP/crypto/compression dependencies and complicates strict Ed25519 + allowlist + egui async progress/cancel integration.

### 3. `UpdatePrefs` persistence (`DATA_DIR/update_prefs.json`)
- Store lightweight preferences in `SavedCampaignsStore::default_data_dir().join("update_prefs.json")`:
  - `auto_check_updates: bool` (default `true`)
  - `skipped_version: Option<String>` (default `None`)
- If the file is missing or corrupt, fall back cleanly to defaults without blocking startup.
- Automatically skip startup network checks when `cfg!(test)` is enabled.

### 4. Per-OS `InstallMode` detection and atomic apply (`crates/atelier-app/src/updater_apply.rs`)
Detect the running install layout from `std::env::current_exe()` and environment variables:
- **Development guard**: If `current_exe()` contains `/target/debug/` or `/target/release/` (or Windows `\` equivalent), classify as `InstallMode::ManualFallback { reason }` so developer builds never overwrite themselves.
- **Write-access check**: Probe creating and deleting a temporary file inside the target directory; if denied (e.g., `Program Files` or read-only `/Applications`), return `InstallMode::ManualFallback`.
- **macOS ARM (`macos-aarch64`)**:
  - Detect enclosing `*.app` bundle (`.../RPG Atelier.app/Contents/MacOS/atelier-app`).
  - Extract verified `.tar.gz` using `flate2::read::GzDecoder` + system `/usr/bin/tar -xzf` (no new Rust `tar` crate needed, preserving macOS executable bits and symlinks cleanly) into a sibling staging dir `.rpg-atelier-update-<ver>/RPG Atelier.app`.
  - Spawn detached `/bin/sh` helper script passing `old_pid`, `staged_app`, and `target_app`:
    1. Wait until `old_pid` exits (bounded timeout).
    2. Move `target_app` -> `target_app.old`, move `staged_app` -> `target_app` (rollback `.old` if move fails).
    3. Remove `target_app.old` and staging dir, then invoke `open -n "$target_app"`.
  - Because `reqwest` downloads do not attach `com.apple.quarantine`, updated bundles bypass Gatekeeper after the user's initial first-launch approval.
- **Windows 11 (`windows-x86_64-installer` vs `windows-x86_64-portable`)**:
  - If `uninstall.exe` exists beside `current_exe()`, treat as `WindowsNsisInstaller`: download `-setup.exe`, spawn `<setup.exe> /S /RELAUNCH` (with `CREATE_NO_WINDOW`), and exit app.
  - Update `packaging/windows/installer.nsi`: in `Function .onInstSuccess` (or end of `SecMain`), detect `/RELAUNCH` via `${GetParameters}`/`${GetOptions}` and `Exec "$INSTDIR\${APP_EXE}"` even in silent `/S` mode.
  - Otherwise treat as `WindowsPortableZip`: extract `atelier-app.exe` from the verified `.zip` using `atelier-core`'s pure-Rust zip parsing (or a small shared helper), rename running `atelier-app.exe` -> `atelier-app.exe.old`, move new `atelier-app.exe` into place, spawn relaunched `atelier-app.exe`, and exit. On every startup, best-effort delete any sibling `atelier-app.exe.old`.
- **Linux (`linux-x86_64-appimage` vs `linux-x86_64-portable`)**:
  - If `$APPIMAGE` is set and points to a writable file, download new `.AppImage` to sibling `.rpg-atelier-update.part`, `chmod 0755`, atomically `std::fs::rename` over `$APPIMAGE`, spawn relaunched `$APPIMAGE`, and exit.
  - Otherwise extract `atelier-app` from `.tar.gz` via `tar -xzf`, `chmod 0755`, atomically `rename` over `current_exe()`, spawn relaunched exe, and exit.
- **Cleanup**: Delete stale staging directories and `atelier-app.exe.old` files best-effort on startup.

### 5. Launcher UI state machine (`crates/atelier-app/src/main.rs`)
- State enum: `Idle`, `Checking`, `UpToDate`, `Available(VerifiedManifest)`, `Downloading { manifest, downloaded, total, cancel_flag }`, `Applying`, `ManualFallback { manifest, downloaded_path }`, `Error(String)`.
- Communicate between background Tokio/thread worker and UI via `std::sync::mpsc` channel + `repaint` callback (matching the existing `ddb_login` / async map-load pattern).
- Render a compact, non-blocking update strip only inside `render_launcher` (plus a subtle `"Check for Updates"` button and `"Auto-check"` toggle). When a campaign is open or a P2P lobby is active, hide update prompts completely so live sessions are never interrupted.

### 6. P2P lobby handshake version exchange (`atelier-net::protocol` / `session`)
- Add optional backward-compatible fields:
  - `WireMessage::Hello`: `#[serde(default)] client_version: String`
  - `WireMessage::Welcome`: `#[serde(default)] host_version: String`
- Populate with `env!("CARGO_PKG_VERSION").to_string()` on send.
- Surface mismatched versions on both sides (client via `NetEvent::ClientConnected` carrying `host_version`; host via `PeerInfo` or a lightweight `NetEvent` notice), displaying a non-blocking status/toast banner without closing or blocking the connection.

## Risks / Trade-offs

- **Loss of `RELEASE_SIGNING_KEY`** → Mitigation: Generate keypair once locally, store in GitHub Actions secret `RELEASE_SIGNING_KEY`, and save an encrypted offline backup (e.g., password manager). Loss requires one manual release rotating `RELEASE_PUBLIC_KEY_B64`.
- **Ad-hoc macOS signature hash changes on update** → Mitigation: Expected until Apple Developer ID signing is added; document in release notes that macOS Login Keychain may re-prompt once after an update if users use D&D Beyond keychain integration.
- **Windows SmartScreen on silent `-setup.exe`** → Mitigation: Verified SHA-256 + Ed25519 confirms origin before launching; if SmartScreen or permissions block execution, fall back cleanly to revealing the downloaded installer path.
- **System `/usr/bin/tar` availability** → Mitigation: Preinstalled on macOS and standard Linux distros; return a clean `ManualFallback` error if `tar` is missing or fails.
