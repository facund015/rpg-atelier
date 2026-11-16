# Spec Delta

## ADDED Requirements

### Requirement: Persist campaign host identity across lobby restarts
The system SHALL bind the Game Master's peer-to-peer endpoint using the campaign's stored host secret key so the campaign's public Lobby ID remains identical across restarts.

#### Scenario: Restarting hosting for the same campaign
- **WHEN** the Game Master stops hosting a campaign, closes and reopens the database, and starts hosting again
- **THEN** the generated public Lobby ID matches the Lobby ID generated during the previous session

### Requirement: Share compact Lobby IDs while accepting legacy tickets
The system SHALL emit a compact public node identifier as the default Lobby ID for peer discovery and accept both compact node identifiers and full serialized address tickets when joining.

#### Scenario: Parsing compact Lobby ID and legacy ticket
- **WHEN** a player enters either a compact public node identifier or an `atelier1:` ticket
- **THEN** the client parses the target peer identity cleanly and dials the host session

### Requirement: Store joined lobbies locally for one-click reconnection
The system SHALL save joined lobby metadata (campaign name, persistent Lobby ID, last nickname, and last joined timestamp) to a local player file and allow removing saved entries.

#### Scenario: Saving and updating a joined lobby bookmark
- **WHEN** a player successfully joins a hosted campaign session
- **THEN** the client saves or updates that campaign's entry in the local saved lobbies list without duplicating the same Lobby ID
