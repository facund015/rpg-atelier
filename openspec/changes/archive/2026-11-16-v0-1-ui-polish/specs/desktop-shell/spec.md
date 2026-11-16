# Spec Delta

## MODIFIED Requirements

### Requirement: Display battlemap canvas alongside session side panel
When a campaign is open or a remote lobby is connected, the application SHALL display a full-bleed interactive battlemap canvas overlaid with floating HUD pills and a collapsible right session drawer for token inspection, scene grid settings, dice rolling, and the session log.

#### Scenario: Opening a campaign displays the tabletop workspace
- **WHEN** the user creates or opens a campaign in the desktop application
- **THEN** the central area renders the full-bleed battlemap canvas with floating navigation, lobby, and tool pills while the collapsible right drawer keeps the inspector, dice roller, and session log accessible

### Requirement: Provide GM Host and Player Join lobby controls in the desktop shell
The application SHALL provide lobby controls on the Launcher and in-session top-right HUD allowing a Game Master to host and copy a persistent Lobby ID (or fallback ticket), or allowing a player without a local campaign file to join a hosted session by nickname and Lobby ID.

#### Scenario: Hosting and displaying connected peers
- **WHEN** the Game Master activates Host Lobby on an open campaign
- **THEN** the interface shows the shareable Lobby ID, a copy action, and the list of connected players

#### Scenario: Joining as a remote player
- **WHEN** a user enters a nickname and Lobby ID and activates Join Lobby
- **THEN** the desktop shell enters the live tabletop workspace synchronized with the host's active scene, tokens, and session log while disabling GM-only scene and map editing controls

## ADDED Requirements

### Requirement: Present a unified campaign and lobby Launcher view
When no local campaign is open and no remote lobby is connected, the application SHALL render a centered Launcher workspace containing campaign creation/opening controls, a manual lobby join card, and the saved lobbies bookmark list.

#### Scenario: Returning to Launcher on idle or close
- **WHEN** the application starts with no active campaign or the user leaves an open campaign or lobby
- **THEN** the window displays the Launcher view with Campaign, Join Lobby, and Saved Lobbies cards without showing an empty grid canvas

### Requirement: Apply the Modern Dark Atelier theme, typography, and monochrome icons
The application SHALL initialize a cohesive dark obsidian slate theme with warm brass primary and sapphire secondary accents, bundled sans and monospace fonts, and monochrome vector icons across all Launcher, HUD, and drawer controls without embedding a WebView.

#### Scenario: Startup initializes design language and monospace data styling
- **WHEN** the desktop window launches on macOS ARM, Windows 11, or Linux
- **THEN** panels, cards, floating HUD pills, buttons, and monospace technical values (Lobby IDs, dice rolls, zoom/distance readouts) render with consistent palette tokens and crisp vector glyphs
