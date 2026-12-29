# Spec Delta

## ADDED Requirements

### Requirement: Collapse Launcher campaign creation and lobby join forms behind saved-list headers
When saved campaigns exist, the `GM` Launcher SHALL hide `Campaign Workspace` behind a `Saved Campaigns` header `+` button opening a dismissible modal, rendering it inline when empty. When saved lobbies exist, the `Player / Co-GM` Launcher SHALL hide `Join P2P Session` behind a `Saved Lobbies` header `+` button opening a dismissible modal, rendering it inline when empty. In-flight joins SHALL show an inline `Cancel` banner regardless of modal state.

#### Scenario: GM creates or opens a campaign from the Saved Campaigns header modal and falls back inline when empty
- **WHEN** a user opens the `GM` Launcher with one or more saved campaigns, clicks the `+` (`New Campaign`) button in the `Saved Campaigns` header to open the modal, selects a system or module option, creates a campaign or opens a custom path, or removes the last saved campaign
- **THEN** `Campaign Workspace` is not pinned alongside `Saved Campaigns` while saved entries exist, the modal accepts system/module dropdown selections without dismissing prematurely, valid create or open actions close the modal and start the campaign flow (while validation errors keep the modal open with feedback), pressing `Escape` or clicking outside/`Close` dismisses the modal, and removing the last saved campaign restores `Campaign Workspace` inline

#### Scenario: Player joins a lobby from the Saved Lobbies header modal, cancels in-flight join, and falls back inline when empty
- **WHEN** a user opens the `Player / Co-GM` Launcher with one or more saved lobbies, clicks the `+` (`Join Lobby`) button in the `Saved Lobbies` header to open the modal, submits a Lobby ID or initiates a join from a saved lobby card, or removes the last saved lobby
- **THEN** `Join P2P Session` is not pinned above `Saved Lobbies` while saved entries exist, submitting a valid join closes the modal and displays an inline `Joining lobby...` banner with a `Cancel` button that aborts the connection attempt regardless of modal state, pressing `Escape` or clicking outside/`Close` dismisses the modal, and removing the last saved lobby restores `Join P2P Session` inline

## MODIFIED Requirements

### Requirement: Present a unified campaign and lobby Launcher view
When no campaign is open or remote lobby connected, the application SHALL render a centered Launcher showing either the role selector (`GM` vs. `Player / Co-GM`) or the role-scoped menus (`GM Character Vault` + `Saved Campaigns` or inline `Campaign Workspace`; `Active Profile`, `Local Characters`, and `Saved Lobbies` or inline `Join P2P Session`) with a `Change Role` action.

#### Scenario: Returning to Launcher on idle or close
- **WHEN** the application starts with no active campaign or the user clicks `Main Menu`, leaves a lobby, or closes the window while a campaign or remote session is open
- **THEN** the window returns cleanly to the Launcher view (starting on role selection at app launch, or preserving the active session's role when returning from a session) without exiting the application or showing an empty grid canvas

### Requirement: Separate GM and Player/Co-GM workflows from a startup role selector
When the application starts with no role selected, the Launcher SHALL prompt the user to choose between Game Master (`GM`) and `Player / Co-GM` (noting that peers join as Player by default and unlock Co-GM controls when promoted by the campaign Host), display only the menus belonging to the chosen role once selected, and provide a control inside the role Launcher header to return to the role selector and switch roles.

#### Scenario: Choosing GM displays only campaign workspace and saved campaigns
- **WHEN** the user starts on the role selector and selects Game Master (`GM`)
- **THEN** the Launcher displays `GM Character Vault` and either `Saved Campaigns` with its `+` (`New Campaign`) modal trigger (when saved campaigns exist) or inline `Campaign Workspace` (when empty), hides player profile and lobby join cards, and shows a `Change Role` action to return to the role selector

#### Scenario: Choosing Player/Co-GM displays only profile and lobby join menus
- **WHEN** the user returns to the role selector via `Change Role` and selects `Player / Co-GM`
- **THEN** the Launcher displays Host-granted Co-GM delegation text alongside the `Active Profile` bar, `Local Characters`, and either `Saved Lobbies` with its `+` (`Join Lobby`) modal trigger (when saved lobbies exist) or inline `Join P2P Session` (when empty), while hiding GM campaign creation and saved campaign cards
