# Spec Delta

## MODIFIED Requirements

### Requirement: Separate GM and Player/Co-GM workflows from a startup role selector
When the application starts with no role selected, the Launcher SHALL prompt the user to choose between Game Master (`GM`) and `Player / Co-GM` (noting that peers join as Player by default and unlock Co-GM controls when promoted by the campaign Host), display only the menus belonging to the chosen role once selected, and provide a control inside the role Launcher header to return to the role selector and switch roles.

#### Scenario: Choosing GM displays only campaign workspace and saved campaigns
- **WHEN** the user starts on the role selector and selects Game Master (`GM`)
- **THEN** the Launcher displays `Campaign Workspace` and `Saved Campaigns` while hiding player profile and lobby join cards, and shows a `Change Role` action to return to the role selector

#### Scenario: Choosing Player/Co-GM displays only profile and lobby join menus
- **WHEN** the user returns to the role selector via `Change Role` and selects `Player / Co-GM`
- **THEN** the Launcher displays Host-granted Co-GM delegation text alongside the `Active Profile` bar, `Join P2P Session`, and `Saved Lobbies` while hiding GM campaign creation and saved campaign cards

## ADDED Requirements

### Requirement: Surface Co-GM role indicators, Host grant/revoke controls, and delegated workspace UI
The UI SHALL display a `CO-GM` HUD pill and `Co-GM` peer badge, provide Host-only `Promote`/`Revoke` controls for live peers and offline saved Co-GMs, and unlock delegated GM workspace controls while keeping hosting, `Main Menu`, role management, and D&D Beyond campaign link Host-only. Live revocation SHALL close open GM popups and clear GM selections.

#### Scenario: Host promotes and revokes live and offline Co-GMs with Host-only boundaries
- **WHEN** the Host views `Lobby Peers` with a connected player and an offline saved Co-GM entry, promotes the connected player, and the Co-GM opens the campaign HUD
- **THEN** the Co-GM sees the `CO-GM` HUD pill, `Co-GM` badge, and delegated Scenes, Maps, Tokens, Characters (all actors, ownership, delete, draft conflicts), Initiative, GM Opposition, and Compendium controls, while `Host Lobby`/`Stop`/`Copy ID`, `Promote`/`Revoke`, `Main Menu`, and D&D Beyond campaign link controls remain hidden on the Co-GM client

#### Scenario: Live revocation cleans up open GM UI immediately
- **WHEN** the Host revokes a connected Co-GM while that peer has the Maps popup, Scenes popup, selected map placement, or Compendium target edit open
- **THEN** the revoked peer immediately closes open GM popups, clears map placement selection and pending draft conflicts, switches its HUD badge back to `PLAYER`, and shows a notification explaining the role change
