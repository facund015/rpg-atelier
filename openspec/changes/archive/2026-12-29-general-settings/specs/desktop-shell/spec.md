# Spec Delta

## ADDED Requirements

### Requirement: Provide General Settings modal with persisted appearance and control preferences
The desktop shell SHALL provide a compact gear icon button on the Launcher and in the active tabletop HUD that opens a dismissible `General Settings` modal. The modal SHALL let users switch curated theme presets, accent color presets, and canvas input mode (`Auto`, `Trackpad`, `Mouse`) with immediate visual updates and reset-to-defaults, persisting all settings in `DATA_DIR/settings.json` (migrating legacy `update_prefs.json` and falling back cleanly on corrupt JSON).

#### Scenario: Opening General Settings and switching theme, accent, and input mode
- **WHEN** a user clicks the gear icon button on the Launcher or tabletop HUD and selects a different theme preset, accent color preset, or canvas input mode
- **THEN** the `General Settings` modal opens with `Appearance`, `Controls`, and `Updates` sections, the UI repaints immediately with the selected palette and input mode, clicking `Reset Defaults` restores `Dark Atelier`, `Brass`, and `Auto`, and pressing `Escape` or `Close` dismisses the modal

#### Scenario: Persisting preferences and migrating legacy update_prefs.json
- **WHEN** the application starts with an existing `DATA_DIR/update_prefs.json` and no `DATA_DIR/settings.json`, or with a corrupt `settings.json`
- **THEN** legacy `auto_check_updates` and `skipped_version` values migrate cleanly into the loaded settings, corrupt JSON falls back to defaults without blocking startup, and subsequent changes save atomically to `DATA_DIR/settings.json`

## MODIFIED Requirements

### Requirement: Provide Launcher-only one-click self-update with per-OS atomic apply and safe fallback
The desktop shell SHALL check for updates asynchronously only on the Launcher, placing update controls inside `General Settings -> Updates` rather than a permanently anchored Launcher bar. When an update is available, downloading, or requires manual fallback on the Launcher, a subtle clickable notification indicator SHALL appear beside the gear button to open `Updates`. Active campaigns and lobbies SHALL hide that indicator and never download, restart, or auto-apply updates in-session.

#### Scenario: Checking, skipping, downloading, and cancelling updates from the Launcher
- **WHEN** the user starts on the Launcher with auto-check enabled, opens `General Settings -> Updates` (directly or via the subtle update notification indicator beside the gear button), clicks `Check for Updates`, clicks `Skip`, or starts and cancels a download while no campaign or lobby is active
- **THEN** no permanently anchored update bar appears across Launcher menus, the notification indicator shows only when an update is available, downloading, or requires manual fallback, skipping persists across restarts for that version without suppressing newer versions, cancelling removes temporary `.part` data, and active campaigns or hosted lobbies hide the notification indicator and disable update download/apply controls

#### Scenario: Applying a verified update atomically across macOS ARM, Windows 11, and Linux
- **WHEN** the user clicks `Update & Restart` inside `General Settings -> Updates` on a writable installed build after download verification succeeds
- **THEN** macOS ARM replaces `RPG Atelier.app` from the verified `.tar.gz` via a detached helper with rollback protection and relaunches without quarantine flags, Windows 11 runs `-setup.exe /S /RELAUNCH` for NSIS installs or swaps `.exe.old` for portable `.zip` installs (cleaning `.old` on next startup), and Linux atomically replaces `$APPIMAGE` or the portable executable and relaunches

#### Scenario: Falling back safely on development builds or read-only install directories
- **WHEN** the running binary resides under a development `target/` directory or a non-writable installation folder (such as `Program Files` or a read-only `/Applications`)
- **THEN** the updater skips in-place binary replacement and offers a button inside `General Settings -> Updates` to reveal/open the verified installer or release page in the browser instead of failing with a permission error
