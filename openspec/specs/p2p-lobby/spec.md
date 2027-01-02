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
The system SHALL persist joined lobby metadata, system configuration, and strict-owner offline actor drafts (`CachedPlayerActor`) scoped by peer profile in the local player lobby file while supporting bookmark removal.

#### Scenario: Saving and updating a joined lobby bookmark
- **WHEN** a player successfully joins a hosted campaign session
- **THEN** the client saves or updates that campaign's entry in the local saved lobbies list without duplicating the same Lobby ID

#### Scenario: Caching owned player characters and editing offline drafts per profile
- **WHEN** a player joins a session with owned characters, goes offline, edits or discards a cached character draft, and re-opens the local lobby store
- **THEN** only characters strictly owned by that profile's peer ID are cached (excluding shared `*` actors), edits mark `dirty` with live `draft_sheet_json`, and discarding restores `base_name` and `base_sheet_json`

### Requirement: Authenticate player sessions with persistent profile identity and metadata
The system SHALL bind a connecting player client's peer-to-peer endpoint using their active user profile's persistent secret key and transmit their display name and accent color during the session handshake so the host and peers observe a stable peer identifier and profile color across sessions.

#### Scenario: Same profile reconnects with identical peer identity
- **WHEN** a player connects to a hosted lobby, disconnects, and later rejoins with the same active profile
- **THEN** the Game Master host observes the exact same public peer identifier (`EndpointId`), display name, and accent color in the lobby peer list

#### Scenario: Switching profiles changes player peer identity
- **WHEN** the player switches to a different active profile before joining a lobby
- **THEN** the host receives the newly selected profile's distinct public peer identifier, display name, and accent color

### Requirement: Synchronize character actors and enforce peer ownership under GM authority
The system SHALL sync `system_config`, `opposition_queue`, and actor state per peer permissions, enforce strict ownership and `gm_only` sanitization on offline `SubmitActorDraft` submissions, and let the host fast-forward non-conflicting drafts or queue diverged drafts for GM resolution.

#### Scenario: Player creates, views, updates, and rolls private characters while other players' sheets stay hidden
- **WHEN** a player creates a character, receives targeted or open opposition challenges, pushes an authorized actor check as a Contest, or is assigned an actor by the GM while another peer owns a different actor and attempts unauthorized edits or private targeting
- **THEN** the host delivers `system_config`, actor state, and private-actor opposition challenges only to owning peers (plus `"All"` challenges to all peers), assigns ownership strictly from `PeerInfo.id`, routes replies against queued challenges back to `source_actor_id` when beating target while falling back inaccessible remote target hints to open visibility, and rejects unauthorized edits or rolls cleanly

#### Scenario: Reconnecting player submits offline draft for fast-forward or GM conflict resolution
- **WHEN** a strict actor owner reconnects with dirty cached drafts and submits `SubmitActorDraft` against `base_rev`, OR a non-owner / unowned peer submits `SubmitActorDraft`
- **THEN** unauthorized submissions are rejected, matching revisions fast-forward onto canonical SQLite storage with incremented `rev` and broadcast `ActorUpserted`, and diverged revisions queue a host conflict pending GM accept, three-way merge, or reject


### Requirement: Synchronize persistently linked offline vault characters under GM authority
The system SHALL allow an authenticated player to bind a local vault character to an actor strictly owned by their peer ID (or request a new owned actor populated from the vault character), and SHALL automatically submit offline linked updates on reconnect (and process explicit `Push` updates) through `SubmitActorDraft` against `last_synced_rev` with `gm_only` sanitization, fast-forward on matching revisions, and GM three-way conflict resolution on diverged revisions.

#### Scenario: Pushing a linked offline vault character update on reconnect
- **WHEN** a strict actor owner edits their linked local vault character offline and reconnects to the hosted lobby (or triggers `Push`) against `last_synced_rev`
- **THEN** the client submits the linked draft automatically, and the host verifies peer ownership and `system_id` compatibility, strips `gm_only` fields, fast-forwards and broadcasts `ActorUpserted` if canonical `rev == last_synced_rev`, or queues a host conflict for GM accept, merge, or reject if canonical `rev` has advanced

### Requirement: Synchronize campaign metadata updates and targeted authoritative roll results
The system SHALL broadcast updated campaign metadata to all connected peers whenever the GM updates the D&D Beyond campaign link live (and include it in `Welcome` for joining peers). When a `"dnd5e"` campaign is linked and the host evaluates a remote player's roll, the host SHALL deliver the structured authoritative roll result exclusively to the initiating peer without including credentials or third-party user IDs.

#### Scenario: GM linking or unlinking a campaign replicates live metadata to all peers
- **WHEN** the GM links or unlinks `ddb_campaign_id` while players are connected to the hosted lobby
- **THEN** every connected peer receives `CampaignMetadataUpdated` and updates its local snapshot metadata, and any peer joining afterward receives the same `ddb_campaign_id` in `Welcome`

#### Scenario: Remote player roll delivers authoritative roll payload only to the initiating peer
- **WHEN** player peer A submits a roll, check, action, or initiative request in a linked `"dnd5e"` campaign while player peer B is also connected
- **THEN** the host evaluates the dice authoritatively and routes `RollFulfilled` exclusively to peer A with exact die faces and total, containing no credentials or D&D Beyond user IDs, while peer B receives no `RollFulfilled` message

### Requirement: Accept and deduplicate external roll log submissions under GM authority
The host SHALL accept `ClientRequest::SubmitExternalRoll` containing a bounded `event_id`, optional `actor_id`, `actor_name`, `summary`, and `source` without credentials or third-party user IDs. The host SHALL validate non-blank bounded fields, verify `is_actor_owner` when `actor_id` is set, and deduplicate incoming `event_id` values across GM-observed and peer-submitted rolls in a bounded set before persisting and broadcasting `ServerBroadcast::LogAppended`.

#### Scenario: Deduplicating a shared external roll across GM and owning peer
- **WHEN** the GM host observes an external roll with `event_id` `evt-101` over its own Game Log connection and the owning player peer also submits `SubmitExternalRoll` with `event_id` `evt-101`
- **THEN** the host records and broadcasts `ServerBroadcast::LogAppended` exactly once for `evt-101` and ignores the duplicate cleanly

#### Scenario: Rejecting unauthorized or malformed external roll submissions
- **WHEN** a connected peer submits `SubmitExternalRoll` for an `actor_id` it does not own, or with blank or oversized `event_id`, `actor_name`, `summary`, or `source` fields
- **THEN** the host rejects the request with `ServerBroadcast::Rejected` and appends nothing to the campaign log

### Requirement: Synchronize multi-map scenes, map library updates, and active-scene assets
The system SHALL replicate multi-map `SceneRecord` placements, `MapRecord` library creations, grid calibration edits, deletions, and scene deletions across connected peers under GM authority. `Welcome` and live updates SHALL enumerate all unique map asset references placed in the active scene so clients prioritize downloading active-scene map blobs before inactive maps while reusing the bounded local LRU disk cache.

#### Scenario: Joining and live-editing a multi-map scene streams all active-scene map assets
- **WHEN** the GM places two maps onto the active scene, repositions or scales one, updates per-placement grid calibration, and a remote player is connected or joins afterward
- **THEN** both live and newly joining peers receive the complete `maps` and multi-map `SceneRecord` state with independent per-placement grids, prioritize fetching all uncached active-scene map blobs over inactive library maps, and render both maps with their calibrated grids

#### Scenario: Rejecting unauthorized remote player scene or map mutations
- **WHEN** a remote player attempts to select/drag a placed map or sends an unauthorized scene or map library mutation
- **THEN** the host rejects the mutation without altering canonical multi-map scene state or the campaign map library

### Requirement: Replicate character-derived compendium snapshots under GM authority
When a GM hosts a lobby, the host SHALL reconcile `campaign-characters` snapshots after every accepted remote or local PC mutation, broadcast only changed or newly added upserts and orphaned deletions via existing snapshot messages, and include the current derived snapshot set in `Welcome` for joining peers. Monster and NPC mutations SHALL never publish or broadcast character-derived snapshots.

#### Scenario: Remote PC creation, edit, or draft push broadcasts reconciled derived snapshots
- **WHEN** a connected player creates a PC, updates its sheet, or pushes an accepted offline draft containing a new spell `Arc Bolt` and later removes `Arc Bolt`
- **THEN** the GM host persists and broadcasts `CompendiumSnapshotUpserted` for `Arc Bolt`, delivers it in `Welcome` to newly joining peers, and broadcasts `CompendiumSnapshotDeleted` once no campaign PC carries `Arc Bolt`

#### Scenario: GM monster and NPC mutations do not replicate derived entries to players
- **WHEN** the GM spawns, edits, or deletes a `monster` or `npc` actor while players are connected
- **THEN** no `campaign-characters` snapshot is created, updated, or broadcast for that actor's abilities or items

### Requirement: Delegate and revoke Co-GM permissions with live snapshot resync and host enforcement
The host SHALL expose `PeerInfo.is_co_gm`, recognize persisted Co-GMs on reconnect, push `PeerListUpdated`, `SnapshotReplaced`, and `DraftConflictsUpdated` on live Promote or Revoke, and enforce `is_co_gm` on every `GmAction` and privileged request. Host-only operations (`co_gms`, lobby hosting, SQLite, `ddb_campaign_id`) SHALL remain blocked for Co-GMs.

#### Scenario: Live promotion and revocation resync full GM visibility and block revoked requests
- **WHEN** the Host promotes a connected player peer to Co-GM and later revokes the role while hidden tokens, private actors, hidden initiative entries, GM opposition challenges, and pending draft conflicts exist
- **THEN** promotion immediately sends `PeerListUpdated` (`is_co_gm: true`), an unsanitized `SnapshotReplaced` (still omitting host secrets and `co_gms`), and `DraftConflictsUpdated`; revocation immediately pushes `is_co_gm: false`, a sanitized player `SnapshotReplaced`, empty `DraftConflictsUpdated`, and rejects any subsequent `GmAction` immediately

#### Scenario: Persisted Co-GM reconnects while non-promoted players and Host-only boundaries remain enforced
- **WHEN** a previously promoted Co-GM reconnects using the same persistent profile key, an unlisted peer joins, or a Co-GM attempts to promote/revoke a peer or alter `ddb_campaign_id`
- **THEN** the persisted Co-GM resumes `is_co_gm: true` automatically, the unlisted peer joins as a standard Player restricted to owned actors, and Host-only admin requests are rejected without mutating Host state

### Requirement: Accept Co-GM map and token image uploads over multiplexed peer streams
The host SHALL accept Co-GM battlemap (`<= 32 MiB`) and token portrait (`<= 5 MiB`) uploads over a dedicated QUIC bidirectional stream on the existing peer `Connection`. It SHALL verify `is_co_gm` before and after reading bytes, validate the BLAKE3 hash and decoded image, store in SQLite, publish via `iroh-blobs`, and broadcast the updated map or token.

#### Scenario: Promoted Co-GM uploads a battlemap and a token portrait
- **WHEN** a promoted Co-GM uploads a valid PNG/JPEG/WebP battlemap (targeting library or library plus active scene) and a token portrait over the peer `Connection`
- **THEN** the host verifies authorization and BLAKE3 integrity, normalizes each image via `prepare_map_image` or `prepare_token_image`, stores the asset in SQLite, publishes the blob via `iroh-blobs`, acknowledges success on the upload stream, and broadcasts `MapUpserted`/`SceneUpdated` or `TokenUpdated`

#### Scenario: Rejecting unauthorized, oversized, or hash-mismatched image uploads
- **WHEN** a standard or revoked player opens an asset upload stream, or a Co-GM sends an upload exceeding the size cap (`32 MiB` map / `5 MiB` portrait) or failing BLAKE3 verification
- **THEN** the host rejects unauthorized peers before reading the payload, rejects oversized or corrupt uploads with a structured ack error, and leaves SQLite, `iroh-blobs`, and connected peers unchanged

### Requirement: Process hosted lobby requests in the background regardless of window focus
While a Game Master hosts a P2P lobby, the host SHALL process incoming peer and Co-GM requests, persist canonical SQLite updates, acknowledge uploads, and broadcast updates on a background loop decoupled from UI paint frames, opting out of macOS App Nap throttling during hosting. Stopping hosting, closing the campaign, host failure, or exiting SHALL release the OS activity assertion cleanly and idle the background loop.

#### Scenario: Player and Co-GM actions persist and broadcast while GM window does not repaint
- **WHEN** a GM starts hosting and stops rendering UI frames (simulating an occluded or background fullscreen Space window) while connected players or Co-GMs move tokens, roll dice, edit sheets, execute Co-GM actions, or upload assets
- **THEN** the background host pump processes every event immediately, writes canonical updates to SQLite, sends upload acknowledgements and broadcasts to peers, and triggers a UI repaint request so returning focus displays all mutations with zero stale state

#### Scenario: Stopping hosting or closing campaign releases App Nap activity assertion and idles background pump
- **WHEN** the GM stops hosting, closes the campaign, receives `HostStopped`, or exits the application
- **THEN** the host immediately releases its OS background-activity assertion, stops background host ticking, and resumes zero-polling sleep until hosting starts again

### Requirement: Exchange client and host versions in lobby handshake and warn on mismatch
The P2P lobby `Hello` and `Welcome` handshake SHALL carry optional `client_version` and `host_version` strings defaulting to empty when omitted by older builds. When a connected client and host report different non-empty versions, both sides SHALL surface a non-blocking mismatch notice without disconnecting the session.

#### Scenario: Differing client and host versions display a non-blocking warning
- **WHEN** a client running version `0.1.0` connects to a host running version `0.2.0` (or vice versa)
- **THEN** the handshake completes normally, the client sees a non-blocking warning identifying the host's version and noting an update may be available, and the host's peer notice indicates the client's differing version

#### Scenario: Legacy peers omitting version fields still connect cleanly
- **WHEN** a peer built before version exchange sends a `Hello` or `Welcome` frame without `client_version` or `host_version`
- **THEN** deserialization succeeds via serde defaults and the lobby session operates normally without errors

### Requirement: Synchronize Fog of War and enforce token privacy under GM and Co-GM authority
The host SHALL accept `GmActionRequest::UpdateSceneFog` only from Host or Co-GMs, persist and replicate updated fog via `SceneUpdated`, and apply fog-aware privacy to `Welcome`, `SnapshotReplaced`, `TokenCreated`, `TokenUpdated`, `TokenMoved`, `ActorUpserted`, `RemoteMoveToken`, and `PublicTargetsUpdated`. Non-owned tokens inside fogged areas SHALL remain hidden from standard players while owned tokens stay accessible.

#### Scenario: Revealing or hiding a fog region updates player tokens and targets live
- **WHEN** the GM or a Co-GM reveals a fogged region containing `Cave Stalker` on the active scene and later hides that region again
- **THEN** players receive `SceneUpdated` with the new fog state, `Cave Stalker` appears via `TokenUpdated` (with `AssetAvailable` if needed) and joins `PublicTargetsUpdated` on reveal, and is removed via `TokenDeleted` and omitted from `PublicTargetsUpdated` on hide

#### Scenario: Moving a non-owned token across a fog boundary updates player visibility and blocks blind moves
- **WHEN** a non-owned token moves from a revealed tile into fog (or from fog into a revealed tile) while a standard player attempts to move a fogged non-owned token
- **THEN** the host sends `TokenDeleted` when the token enters fog, sends `AssetAvailable` + `TokenUpdated` when it exits fog, and rejects any remote move attempt against a fogged non-owned token

#### Scenario: Rejecting unauthorized player fog updates while allowing Co-GMs
- **WHEN** a standard player sends `GmActionRequest::UpdateSceneFog` and a promoted Co-GM sends the same request
- **THEN** the host rejects the standard player's request without modifying fog state, while the Co-GM's update persists to SQLite and replicates to all connected peers

### Requirement: Synchronize scene AoE templates and drawings via atomic owner-enforced operations
The host SHALL process `MutateSceneOverlay` requests atomically by assigning IDs and verified `owner_peer_id`, enforcing ownership (players edit or clear only their own items; GM/Co-GM edit any or clear all), persisting to SQLite, broadcasting `SceneOverlaysUpdated`, and including overlays in `Welcome` and `SnapshotReplaced`. Unauthorized, invalid, or over-cap mutations SHALL be rejected.

#### Scenario: Concurrent player and GM/Co-GM overlay edits merge cleanly
- **WHEN** a connected player adds a template or stroke while the GM or a Co-GM adds a different template or stroke on the same scene
- **THEN** the host applies each atomic operation sequentially with distinct IDs and verified `owner_peer_id`, persists the merged `SceneOverlays` to SQLite, and broadcasts `SceneOverlaysUpdated` to all peers

#### Scenario: Rejecting unauthorized cross-player edits, deletes, and clear-all requests
- **WHEN** a standard player attempts to update, move, or delete another peer's template or stroke, or sends `ClearTemplates { all: true }` or `ClearDrawings { all: true }`
- **THEN** the host rejects the request without modifying SQLite or broadcasting an overlay update

### Requirement: Broadcast rate-limited ephemeral map pings with GM-only camera pull
The host SHALL broadcast ephemeral `SendPing` requests as `PingEmitted` without writing to SQLite, validating finite coordinates and active scene membership and enforcing a `300 ms` per-peer rate limit. Only Host and Co-GMs MAY set `pull_camera` to `true`; standard player camera-pull requests SHALL be rejected.

#### Scenario: Broadcasting player and GM pings without persistence
- **WHEN** a connected player or GM sends a valid `SendPing` on the active scene (and stays outside the `300 ms` cooldown)
- **THEN** the host broadcasts `PingEmitted` with the peer's verified ID, nickname, and profile color to all peers without modifying SQLite, while bursts inside `300 ms` from the same peer are throttled

#### Scenario: Rejecting standard player camera pull while allowing GM and Co-GM pull
- **WHEN** a standard player sends `SendPing` with `pull_camera: true`, and a GM or Co-GM sends `SendPing` with `pull_camera: true`
- **THEN** the host rejects the standard player's camera-pull request, while the GM or Co-GM ping broadcasts with `pull_camera: true` to connected peers
