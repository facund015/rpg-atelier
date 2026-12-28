# Spec Delta

## ADDED Requirements

### Requirement: Run native sign-in WebView and OS data paths reliably on Windows 11 and Linux
On Windows 11 and Linux, the opt-in sign-in subprocess SHALL store transient browser data in a per-session temporary directory deleted on exit, work on both Wayland and X11 on Linux, poll cookies after authentication popups, and fall back to URL-scoped cookie queries. Windows release builds SHALL hide console windows, and OS data, cache, and compendium paths SHALL ignore empty environment variables while preserving existing macOS paths.

#### Scenario: Launching from a read-only Windows installation without a console window
- **WHEN** a user runs the Windows release binary installed in a read-only directory and triggers opt-in third-party sign-in
- **THEN** neither the main window nor the sign-in subprocess flashes a console window, the subprocess writes transient WebView data only to a temporary folder cleaned up on exit, cookie capture reads the session token cleanly without printing secrets, and empty `LOCALAPPDATA` falls back to `APPDATA`, `USERPROFILE\AppData\Local`, or temp storage

#### Scenario: Running sign-in and resolving OS directories on Linux Wayland and X11
- **WHEN** a user launches the application on Linux under Wayland or X11 and resolves local data, cache, and compendium directories with empty or set XDG environment variables
- **THEN** the sign-in subprocess embeds its WebView inside a GTK container compatible with both Wayland and X11, cleans up transient WebView data on exit, and resolves data and compendium directories under `$XDG_DATA_HOME/rpg-atelier` (or `~/.local/share/rpg-atelier`) and cache under `$XDG_CACHE_HOME/rpg-atelier/assets` (or `~/.cache/rpg-atelier/assets`)

### Requirement: Package cross-platform release archives and native installers via manual workflows
The repository SHALL provide per-OS packaging scripts and strictly `workflow_dispatch`-only CI and release workflows for macOS ARM, Windows 11, and Linux. CI SHALL enforce zero warnings and verify tests across default and `--no-default-features` builds, while release packaging SHALL emit portable archives, native installers (Windows NSIS `.exe`, Linux `.AppImage`, macOS `.dmg`), and `SHA256SUMS.txt` alongside a documented cross-platform smoke checklist.

#### Scenario: Running manual CI verification across macOS, Windows, and Linux
- **WHEN** a maintainer triggers the CI workflow manually via `workflow_dispatch`
- **THEN** the matrix runs on `ubuntu-latest`, `windows-latest`, and `macos-latest` with all required Linux desktop and D-Bus packages installed, enforces zero warnings, runs workspace tests, and verifies both default features and `--no-default-features` builds without running on push, pull request, or tag events

#### Scenario: Generating cross-platform release installers, portable archives, and checksums
- **WHEN** a maintainer triggers the release workflow manually via `workflow_dispatch` (or runs the OS packaging script locally)
- **THEN** the build produces the platform's release portable archive and native installer (`.zip` and NSIS `.exe` on Windows, `.tar.gz` and `.AppImage` on Linux, `.app` `.tar.gz` and `.dmg` on macOS ARM) plus `SHA256SUMS.txt` without printing secrets or bundling WebView runtimes into the main VTT window
