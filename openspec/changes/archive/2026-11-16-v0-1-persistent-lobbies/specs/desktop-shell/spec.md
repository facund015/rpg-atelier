# Spec Delta

## MODIFIED Requirements

### Requirement: Provide GM Host and Player Join lobby controls in the desktop shell
The application SHALL provide lobby controls in the top bar and side panel allowing a Game Master to host and copy a persistent Lobby ID (or fallback ticket), or allowing a player without a local campaign file to join a hosted session by nickname and Lobby ID.

#### Scenario: Hosting and displaying connected peers
- **WHEN** the Game Master activates Host Lobby on an open campaign
- **THEN** the interface shows the shareable invite ticket, a copy action, and the list of connected players

#### Scenario: Joining as a remote player
- **WHEN** a user enters a nickname and invite ticket and activates Join Lobby
- **THEN** the desktop shell enters the live tabletop workspace synchronized with the host's active scene, tokens, and session log while disabling GM-only scene and map editing controls

## ADDED Requirements

### Requirement: Display saved lobbies for one-click player rejoining
When not connected to a remote lobby or hosting, the application SHALL display previously joined lobbies with one-click Join and Remove controls so players do not need to re-enter a Lobby ID across sessions.

#### Scenario: Rejoining a saved lobby in one click
- **WHEN** a returning player clicks Join next to a saved campaign entry
- **THEN** the application populates the saved nickname and Lobby ID and initiates connection to the Game Master's lobby immediately
