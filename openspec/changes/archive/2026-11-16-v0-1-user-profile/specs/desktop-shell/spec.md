# Spec Delta

## ADDED Requirements

### Requirement: Manage and switch active user profile from the Launcher
When on the Launcher, the application SHALL display a compact Active Profile bar showing the current profile's display name and accent color swatch alongside a one-click switcher and a quick Create / Edit / Remove modal (exposing each profile's persistent P2P ID only via a persistent selectable `Copy ID` hover popup inside the Manage modal, hidden from the main menu), and shall surface peer accent colors in the active session HUD and `Lobby Peers` list.

#### Scenario: Creating and editing a profile in the Launcher modal
- **WHEN** the user opens the profile modal from the Launcher Active Profile bar, creates or edits a profile with a display name and swatch color, and saves
- **THEN** the Launcher Active Profile bar updates immediately to show the new active profile's name and color swatch and persists the change to disk

#### Scenario: Using active profile automatically in session HUD and peer list
- **WHEN** a player joins a lobby using their active profile
- **THEN** their connected HUD pill, default dice actor label, and `Lobby Peers` drawer entry reflect their active profile display name and accent color without manual per-join nickname entry

## MODIFIED Requirements

### Requirement: Provide GM Host and Player Join lobby controls in the desktop shell
The application SHALL provide lobby controls on the Launcher and in-session top-right HUD allowing a Game Master to host, copy, and inspect a persistent Lobby ID in a hover popup, or allowing a player without a local campaign file to join a hosted session using their active profile without duplicating in-flight join requests.

#### Scenario: Hosting and displaying connected peers
- **WHEN** the Game Master activates Host Lobby on an open campaign
- **THEN** the interface shows a `Copy ID` action with a persistent selectable hover popup for the Lobby ID and the list of connected players

#### Scenario: Joining as a remote player
- **WHEN** a user enters a Lobby ID and activates Join Lobby with an active profile selected
- **THEN** all manual and saved-lobby join controls stay disabled until connection completes or fails, and upon connecting the desktop shell enters the live tabletop workspace while authenticating with the active profile and disabling GM-only editing controls

### Requirement: Display saved lobbies for one-click player rejoining
When not connected to a remote lobby or hosting, the application SHALL display previously joined lobbies with one-click Join and Remove controls so players do not need to re-enter a Lobby ID across sessions.

#### Scenario: Rejoining a saved lobby in one click
- **WHEN** a returning player clicks Join next to a saved campaign entry
- **THEN** the application uses the currently active profile and the saved Lobby ID, disables all join controls while connecting, and initiates connection to the Game Master's lobby

### Requirement: Present a unified campaign and lobby Launcher view
When no local campaign is open and no remote lobby is connected, the application SHALL render a centered Launcher workspace containing the compact Active Profile bar, campaign creation/opening controls, a manual lobby join card, the saved campaigns card list, and the saved lobbies bookmark list.

#### Scenario: Returning to Launcher on idle or close
- **WHEN** the application starts with no active campaign or the user clicks `Main Menu`, leaves a lobby, or closes the window while a campaign or remote session is open
- **THEN** the window returns cleanly to the Launcher view without exiting the application or showing an empty grid canvas
