# Proposal

## Why

The permanently anchored update-check footer across Launcher menus adds constant visual clutter, while users have no centralized place to configure application-wide preferences such as theme, accent color, input controls, and updates. Consolidating these into a `General Settings` modal accessible from a compact gear button cleans up the Launcher and tabletop HUD and makes visual customization immediately available without interrupting live sessions.

## What Changes

- Add persistent application settings (`DATA_DIR/settings.json`) storing theme preset, accent color preset, canvas input mode, and update preferences, migrating existing `DATA_DIR/update_prefs.json` transparently on first load.
- Refactor `crates/atelier-app/src/theme.rs` to support live-switchable curated theme presets (`Dark Atelier` default, `Midnight`, `Atelier Light`) and accent presets (`Brass` default, `Sapphire`, `Emerald`, `Crimson`, `Amethyst`, `Copper`) with live `egui::Context` style updates and thread-local palette isolation for parallel tests.
- Add a compact gear icon button (`General Settings`) in the Launcher top-right corner (spanning Role Selector, GM, Player, and Vault views without adding vertical height to Launcher flow) and in the in-session top-right HUD pill.
- Remove the permanently anchored Launcher update footer (`render_launcher_update_footer`) and top update banner (`render_launcher_update_banner`), replacing them on the Launcher with a subtle clickable update notification indicator beside/on the gear button that appears only when an update is available, downloading, or requires manual fallback.
- Add a dismissible `General Settings` modal containing `Appearance`, `Controls`, and `Updates` sections; keep active-session safety by hiding the update notification indicator and disabling update download/restart while a campaign or lobby is open.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-shell`: Add `General Settings` modal requirements for persisted appearance and control preferences, and modify the self-update requirement so update controls live inside `General Settings -> Updates` with a subtle Launcher notification indicator instead of a permanently anchored Launcher bar.

## Impact

- Affected code: `crates/atelier-app/src/theme.rs`, `crates/atelier-app/src/main.rs`, and `crates/atelier-app/src/canvas.rs`.
- Affected specs and docs: `openspec/specs/desktop-shell/spec.md` and `vault/10-Decisions/DEC-012 UI Design Language and Visual Polish.md`.
- No breaking changes to P2P wire protocol, campaign SQLite schema, or `atelier-net` signing/verification.
