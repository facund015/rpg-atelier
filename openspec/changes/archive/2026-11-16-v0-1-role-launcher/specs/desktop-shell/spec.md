# Spec Delta

## ADDED Requirements

### Requirement: Separate GM and Player/Co-GM workflows from a startup role selector
When the application starts with no role selected, the Launcher SHALL prompt the user to choose between Game Master (`GM`) and `Player / Co-GM` (including explanatory text noting Co-GM delegation as a planned future capability), display only the menus belonging to the chosen role once selected, and provide a control inside the role Launcher header to return to the role selector and switch roles.

#### Scenario: Choosing GM displays only campaign workspace and saved campaigns
- **WHEN** the user starts on the role selector and selects Game Master (`GM`)
- **THEN** the Launcher displays `Campaign Workspace` and `Saved Campaigns` while hiding player profile and lobby join cards, and shows a `Change Role` action to return to the role selector

#### Scenario: Choosing Player/Co-GM displays only profile and lobby join menus
- **WHEN** the user returns to the role selector via `Change Role` and selects `Player / Co-GM`
- **THEN** the Launcher displays Co-GM future-capability text alongside the `Active Profile` bar, `Join P2P Session`, and `Saved Lobbies` while hiding GM campaign creation and saved campaign cards

## MODIFIED Requirements

### Requirement: Present a unified campaign and lobby Launcher view
When no local campaign is open and no remote lobby is connected, the application SHALL render a centered Launcher workspace presenting either the startup role selector (`GM` vs. `Player / Co-GM`) or the role-scoped menus (`Campaign Workspace` and `Saved Campaigns` for `GM`; `Active Profile`, `Join P2P Session`, and `Saved Lobbies` for `Player / Co-GM`) with a `Change Role` action.

#### Scenario: Returning to Launcher on idle or close
- **WHEN** the application starts with no active campaign or the user clicks `Main Menu`, leaves a lobby, or closes the window while a campaign or remote session is open
- **THEN** the window returns cleanly to the Launcher view (starting on role selection at app launch, or preserving the active session's role when returning from a session) without exiting the application or showing an empty grid canvas
