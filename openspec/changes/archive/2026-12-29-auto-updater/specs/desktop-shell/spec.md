# Spec Delta

## ADDED Requirements

### Requirement: Publish and verify Ed25519-signed release update manifests
The release workflow SHALL generate and upload an Ed25519-signed `latest.json` manifest and detached `latest.json.sig` covering all five update targets (`macos-aarch64`, `windows-x86_64-installer`, `windows-x86_64-portable`, `linux-x86_64-appimage`, `linux-x86_64-portable`). Clients SHALL verify HTTPS origin, detached Ed25519 signature, strict SemVer upgrade order, and asset SHA-256 digest before applying any download.

#### Scenario: Generating and verifying a valid signed release manifest
- **WHEN** a release is published with `RELEASE_SIGNING_KEY` configured and a client checks `latest.json` and `latest.json.sig` whose version exceeds the running binary
- **THEN** the client accepts the manifest signature against its embedded public key, resolves the matching platform entry, downloads the archive or installer over HTTPS from the allowed release host, verifies its exact byte size and SHA-256 digest, and marks it ready to apply

#### Scenario: Rejecting tampered, downgraded, or off-origin update artifacts
- **WHEN** `latest.json.sig` fails Ed25519 verification, the manifest version is equal to or older than the running version, an asset URL uses HTTP or an unapproved host/path, or the downloaded file fails SHA-256 verification
- **THEN** the client rejects the update immediately, deletes any partial `.part` file, never executes or replaces the installed binary, and displays a clear error message in the Launcher

### Requirement: Provide Launcher-only one-click self-update with per-OS atomic apply and safe fallback
The desktop shell SHALL check for updates asynchronously only on the Launcher (never interrupting an active campaign or lobby), exposing a manual `Check for Updates` control, non-blocking update banner, progress/cancel download controls, `Skip`, and persisted auto-check preference. Verified updates SHALL apply atomically per OS and relaunch, or fall back to opening the downloaded installer or release page on read-only or development builds.

#### Scenario: Checking, skipping, downloading, and cancelling updates from the Launcher
- **WHEN** the user starts on the Launcher with auto-check enabled (or clicks `Check for Updates`), clicks `Skip`, or starts and cancels a download while no campaign or lobby is active
- **THEN** update status updates asynchronously without blocking UI rendering, skipping persists across restarts for that version without suppressing newer versions, cancelling removes temporary `.part` data, and active campaigns or hosted lobbies never display restart prompts or close automatically

#### Scenario: Applying a verified update atomically across macOS ARM, Windows 11, and Linux
- **WHEN** the user clicks `Update & Restart` on a writable installed build after download verification succeeds
- **THEN** macOS ARM replaces `RPG Atelier.app` from the verified `.tar.gz` via a detached helper with rollback protection and relaunches without quarantine flags, Windows 11 runs `-setup.exe /S /RELAUNCH` for NSIS installs or swaps `.exe.old` for portable `.zip` installs (cleaning `.old` on next startup), and Linux atomically replaces `$APPIMAGE` or the portable executable and relaunches

#### Scenario: Falling back safely on development builds or read-only install directories
- **WHEN** the running binary resides under a development `target/` directory or a non-writable installation folder (such as `Program Files` or a read-only `/Applications`)
- **THEN** the updater skips in-place binary replacement and offers a button to reveal/open the verified installer or release page in the browser instead of failing with a permission error
