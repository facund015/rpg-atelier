# p2p-lobby Specification

## Purpose

Provides cloudless peer-to-peer session hosting from the Game Master's desktop client, invite-ticket player joining, GM-authoritative live synchronization of scenes, tokens, and dice logs, and bounded local caching of synced map assets.

## Requirements

### Requirement: Host a cloudless P2P campaign lobby
The application SHALL allow a Game Master with an open campaign to start and stop a peer-to-peer session lobby directly from the desktop client and obtain a shareable invite ticket.

#### Scenario: Starting a GM-hosted lobby
- **WHEN** the Game Master opens a campaign and activates lobby hosting
- **THEN** the system starts a peer-to-peer listener, generates a non-empty invite ticket, and displays connected player presence

#### Scenario: Stopping a hosted lobby
- **WHEN** the Game Master stops hosting an active lobby
- **THEN** connected players are notified of disconnect cleanly and local campaign data remains intact on disk

### Requirement: Join a GM-hosted lobby using an invite ticket
The application SHALL allow a player on any supported desktop platform to join a live campaign session using a nickname and the Game Master's invite ticket.

#### Scenario: Player connects with a valid ticket
- **WHEN** a player submits a non-empty nickname and valid invite ticket
- **THEN** the client establishes an encrypted peer-to-peer session and receives the current campaign name, active scene, tokens, and recent session log

#### Scenario: Rejecting blank nickname or malformed ticket
- **WHEN** a player attempts to join with a blank nickname or an invalid invite ticket
- **THEN** the client reports a clear connection or validation error without crashing

### Requirement: Synchronize live scene, token, and dice roll state under GM authority
The system SHALL replicate scene grid/map updates, token spawns/moves/updates/deletions, and dice roll log entries across all connected session peers while enforcing GM authority on administrative actions.

#### Scenario: Player moves a token and rolls dice in a live session
- **WHEN** a connected player drags a token or submits a dice roll
- **THEN** the Game Master host validates and records the change and broadcasts the updated token coordinates or roll log entry to every connected peer

#### Scenario: Rejecting unauthorized player administrative changes
- **WHEN** a player peer sends a scene edit, map replacement, token spawn, or token deletion message
- **THEN** the Game Master host ignores or rejects the unauthorized mutation without modifying canonical campaign state

### Requirement: Transfer and cache map assets peer-to-peer by content hash
The system SHALL transfer active scene map images on demand by content hash from the Game Master host to connected players and store downloaded assets in a bounded local LRU disk cache.

#### Scenario: Fetching an uncached battlemap image
- **WHEN** a connected player enters a scene whose map hash is not present in their local asset cache
- **THEN** the player client fetches the asset peer-to-peer, verifies its content hash, writes it to the local cache, and renders the map

#### Scenario: Skipping transfer for already cached assets and enforcing cache cap
- **WHEN** a player already has an asset matching the scene's content hash or the cache exceeds its configured byte limit
- **THEN** the client reuses the cached file without re-downloading it and evicts the least-recently-used cached assets to stay within the cap
