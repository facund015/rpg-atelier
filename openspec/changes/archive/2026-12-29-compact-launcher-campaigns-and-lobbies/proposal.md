# Proposal

## Why

On both Launcher role menus, the `Campaign Workspace` card (for GM) and the `Join P2P Session` card (for Player / Co-GM) remain permanently visible alongside `Saved Campaigns` and `Saved Lobbies` even when returning users already have saved campaigns or bookmarked lobbies. Replicating the compact `+` trigger and empty-list inline fallback established by `compact-characters-sidebar-toolbar` keeps both role menus focused on saved sessions while preserving direct onboarding for first-time users.

## What Changes

- Collapse the GM `Campaign Workspace` form (create campaign and open custom `.sqlite` path) behind a `+` button (`New Campaign` on wide headers, icon-only `+` with tooltip on narrow headers) in the `Saved Campaigns` card header whenever at least one saved campaign exists; keep `Campaign Workspace` rendered inline when zero saved campaigns exist.
- Collapse the Player / Co-GM `Join P2P Session` form behind a `+` button (`Join Lobby` on wide headers, icon-only `+` with tooltip on narrow headers) in the `Saved Lobbies` card header whenever at least one saved lobby exists; keep `Join P2P Session` rendered inline when zero saved lobbies exist.
- Add an inline `Joining lobby...` status banner with a `Cancel` button on the Player / Co-GM Launcher whenever `is_joining_lobby()` is true (mirroring the GM Launcher's `Opening campaign...` banner) so users can cancel an in-flight join even after the modal closes or when joining from a saved lobby card.
- Arrange `GM Character Vault` / `Local Characters` as compact full-width summary cards above the full-width `Saved Campaigns` / `Saved Lobbies` list cards whenever saved items exist, using a 2-column subcard grid on wide viewports when two or more entries are present.
- Leave the pending `general-settings` change and in-session sidebar behavior unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-shell`: Collapse GM `Campaign Workspace` and Player `Join P2P Session` forms into dismissible modals triggered from saved-list header `+` buttons when saved items exist (with inline fallback when empty), and add an inline connecting banner with `Cancel` on the Player / Co-GM Launcher.

## Impact

- Affected code: `crates/atelier-app/src/main.rs` (Launcher modal state flags, shared form body helpers, GM and Player Launcher layout methods, modal rendering order, and headless UI tests).
- No changes to campaign SQLite storage, saved campaign/lobby JSON schemas, P2P wire protocol, or `vault/` architectural decisions.
- Out of scope: modifying `openspec/changes/general-settings/`, altering the Characters sidebar toolbar, or changing offline sheet / Character Vault screens.
