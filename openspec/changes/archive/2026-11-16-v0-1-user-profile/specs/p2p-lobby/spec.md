# Spec Delta

## ADDED Requirements

### Requirement: Authenticate player sessions with persistent profile identity and metadata
The system SHALL bind a connecting player client's peer-to-peer endpoint using their active user profile's persistent secret key and transmit their display name and accent color during the session handshake so the host and peers observe a stable peer identifier and profile color across sessions.

#### Scenario: Same profile reconnects with identical peer identity
- **WHEN** a player connects to a hosted lobby, disconnects, and later rejoins with the same active profile
- **THEN** the Game Master host observes the exact same public peer identifier (`EndpointId`), display name, and accent color in the lobby peer list

#### Scenario: Switching profiles changes player peer identity
- **WHEN** the player switches to a different active profile before joining a lobby
- **THEN** the host receives the newly selected profile's distinct public peer identifier, display name, and accent color

## MODIFIED Requirements

### Requirement: Join a GM-hosted lobby using an invite ticket
The application SHALL allow a player on any supported desktop platform to join a live campaign session using their active user profile and the Game Master's invite ticket.

#### Scenario: Player connects with a valid ticket
- **WHEN** a player with a valid active user profile submits a valid invite ticket
- **THEN** the client binds its endpoint to the profile's secret key, sends the profile display name and accent color in `Hello`, establishes an encrypted peer-to-peer session, and receives the current campaign name, active scene, tokens, peers, and recent session log

#### Scenario: Rejecting blank nickname or malformed ticket
- **WHEN** a player attempts to join with a blank display name or an invalid invite ticket
- **THEN** the client reports a clear connection or validation error without crashing
