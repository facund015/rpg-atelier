# Release Smoke Checklist (Issue #109)

Run this checklist on each target OS (`Windows 11`, `Linux` Wayland + X11, and `macOS ARM`) before closing a release or Issue #109.

## 1. Build & Launch Profiles
- [ ] Default release binary installs and launches cleanly with native GPU rendering (no embedded WebView runtime in the main process):
  - Windows 11: NSIS `setup.exe` (default per-user install under `%LOCALAPPDATA%\Programs\RPG Atelier`) and portable `.zip`. Confirm zero console window flash on launch.
  - Linux: `.AppImage` and portable `.tar.gz` on both Wayland and X11 sessions.
  - macOS ARM: `.dmg` drag-to-Applications (`RPG Atelier.app`) and portable `.tar.gz`.
- [ ] `--no-default-features` release binary builds with zero warnings, launches cleanly, and hides/disables D&D Beyond authenticated sign-in cleanly.
- [ ] Note expected unsigned-binary warnings (Windows SmartScreen "More info -> Run anyway"; macOS Gatekeeper right-click "Open" or local `codesign`).

## 2. OS-Standard Directories
- [ ] Confirm data, cache, and compendiums directories resolve to expected locations (and ignore empty env overrides):
  - Windows 11:
    - Data: `%LOCALAPPDATA%\rpg-atelier` (fallback: `%APPDATA%\rpg-atelier`, `%USERPROFILE%\AppData\Local\rpg-atelier`).
    - Compendiums: `%LOCALAPPDATA%\rpg-atelier\compendiums`.
    - Asset cache: `%LOCALAPPDATA%\rpg-atelier\assets`.
  - Linux:
    - Data: `$XDG_DATA_HOME/rpg-atelier` (default `~/.local/share/rpg-atelier`).
    - Compendiums: `$XDG_DATA_HOME/rpg-atelier/compendiums` (default `~/.local/share/rpg-atelier/compendiums`).
    - Asset cache: `$XDG_CACHE_HOME/rpg-atelier/assets` (default `~/.cache/rpg-atelier/assets`).
  - macOS ARM:
    - Data: `~/.local/share/rpg-atelier`.
    - Compendiums: `~/Library/Application Support/rpg-atelier/compendiums`.
    - Asset cache: `~/.cache/rpg-atelier/assets`.
- [ ] Windows only: verify native file picker works when selecting a folder inside a drive root (for example, `C:\`).

## 3. Keychain & Sign-In WebView Subprocess (`ddb-auth` / `ddb-webview`)
- [ ] Confirm D&D Beyond account modal connects via the OS keychain (Credential Manager on Windows, Secret Service / D-Bus keyring on Linux, Login Keychain on macOS).
- [ ] Confirm in-memory session caching prevents repeated keychain prompts during normal UI redraws.
- [ ] Confirm `Retry Keychain` re-attempts reading the credential after unlocking or approving access.
- [ ] Trigger native sign-in (`--ddb-login --profile <id>`):
  - Subprocess opens a visible native WebView window (zero console window flash on Windows).
  - Works when installed in a read-only directory (for example, `C:\Program Files\RPG Atelier` on Windows).
  - Completing sign-in stores `CobaltSession` in the OS keychain, prints only `ok` (never secrets), cleans up its temporary `WebContext` directory, and exits leaving zero WebView runtime inside the main VTT process.
  - Cancelling sign-in prints `cancelled` and returns cleanly to the account modal.
  - Advanced "paste session cookie" fallback still works when WebKitGTK is absent or SSO is blocked.

## 4. Core VTT End-to-End Smoke Test
- [ ] Create a new campaign, close it, and reopen from Saved Campaigns.
- [ ] Host a P2P lobby on one machine and join from a second peer using the compact Lobby ID.
  - macOS Host: switch fullscreen Spaces while a player moves a token, rolls dice, or edits a sheet; verify updates persist and broadcast immediately.
- [ ] Create multiple scenes, place maps (including duplicate placements with independent grids), drag maps via double-click, and verify live sync to connected peers.
- [ ] Open `Compendium Manager`, import a schema v2 compendium folder or `.zip` archive, and confirm entry counts persist across restart.
- [ ] Open `Compendium Browser`, preview v2 fields (`effects`, `damage_parts`, `upcast_scaling`), switch targets using the fused `Add to <target>` dropdown button, and apply an entry without closing the browser.
- [ ] Confirm uninstalling the Windows NSIS package removes application binaries and shortcuts while preserving `%LOCALAPPDATA%\rpg-atelier`.
