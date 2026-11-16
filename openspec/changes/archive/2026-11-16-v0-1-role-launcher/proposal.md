# Proposal

## Why

The Launcher currently renders campaign creation/opening, saved campaigns, user profiles, manual lobby joining, and saved lobbies all at once, making the main menu feel cluttered as features grow. Separating Game Master and Player/Co-GM workflows behind an initial role selector keeps each view focused on the duties of the chosen role while still letting users switch roles at any time.

## What Changes

- Start the desktop Launcher on a role selection view offering two clear paths: **Game Master (GM)** and **Player / Co-GM** (including descriptive text noting Co-GM permissions as an upcoming future feature).
- Scope GM Launcher view exclusively to campaign authoring (`Campaign Workspace` and `Saved Campaigns`).
- Scope Player / Co-GM Launcher view exclusively to player identity and connectivity (`Active Profile` bar + `User Profiles` modal, `Join P2P Session`, and `Saved Lobbies`).
- Add a back / `Change Role` action inside each role's Launcher header so users can return to the role selector and switch roles freely (and cancel any open `User Profiles` modal or pending state cleanly when leaving Player/Co-GM).

## Capabilities

### New Capabilities
*(none — changes strictly organize existing `desktop-shell` Launcher presentation)*

### Modified Capabilities
- `desktop-shell`: Gate the Launcher behind an initial `GM` vs `Player / Co-GM` role selector, render only the menus matching the selected role, show informational text about upcoming Co-GM features, and allow navigating back to change roles.

## Impact

- `crates/atelier-app`: Add `LauncherRole` enum (`Gm`, `Player`) on `AtelierApp`, render role-picker cards when `launcher_role` is `None`, conditionally display GM or Player/Co-GM Launcher cards with a `Change Role` button, and add headless `egui` unit tests verifying role switching and menu separation.
