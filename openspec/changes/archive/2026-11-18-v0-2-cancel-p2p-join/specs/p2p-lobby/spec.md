# Spec Delta

## MODIFIED Requirements

### Requirement: Join a GM-hosted lobby using an invite ticket
The application SHALL allow a player on any supported desktop platform to join a live campaign session using their active user profile and the Game Master's invite ticket, and SHALL allow canceling an in-flight connection attempt cleanly.

#### Scenario: Player connects with a valid ticket
- **WHEN** a player with a valid active user profile submits a valid invite ticket
- **THEN** the client binds its endpoint to the profile's secret key, sends the profile display name and accent color in `Hello`, establishes an encrypted peer-to-peer session, and receives the current campaign name, active scene, tokens, peers, and recent session log

#### Scenario: Rejecting blank nickname or malformed ticket
- **WHEN** a player attempts to join with a blank display name or an invalid invite ticket
- **THEN** the client reports a clear connection or validation error without crashing

#### Scenario: Canceling an in-flight join attempt
- **WHEN** a player cancels an in-flight lobby connection attempt before the session handshake finishes
- **THEN** the client aborts the in-flight connection task cleanly and ignores any late events from the cancelled attempt
