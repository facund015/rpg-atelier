## MODIFIED Requirements

### Requirement: Store joined lobbies locally for one-click reconnection
The system SHALL persist joined lobby metadata, system configuration, and strict-owner offline actor drafts (`CachedPlayerActor`) scoped by peer profile in the local player lobby file while supporting bookmark removal.

#### Scenario: Saving and updating a joined lobby bookmark
- **WHEN** a player successfully joins a hosted campaign session
- **THEN** the client saves or updates that campaign's entry in the local saved lobbies list without duplicating the same Lobby ID

#### Scenario: Caching owned player characters and editing offline drafts per profile
- **WHEN** a player joins a session with owned characters, goes offline, edits or discards a cached character draft, and re-opens the local lobby store
- **THEN** only characters strictly owned by that profile's peer ID are cached (excluding shared `*` actors), edits mark `dirty` with live `draft_sheet_json`, and discarding restores `base_name` and `base_sheet_json`

### Requirement: Synchronize character actors and enforce peer ownership under GM authority
The system SHALL sync `system_config`, `opposition_queue`, and actor state per peer permissions, enforce strict ownership and `gm_only` sanitization on offline `SubmitActorDraft` submissions, and let the host fast-forward non-conflicting drafts or queue diverged drafts for GM resolution.

#### Scenario: Player creates, views, updates, and rolls private characters while other players' sheets stay hidden
- **WHEN** a player creates a character, receives targeted or open opposition challenges, pushes an authorized actor check as a Contest, or is assigned an actor by the GM while another peer owns a different actor and attempts unauthorized edits or private targeting
- **THEN** the host delivers `system_config`, actor state, and private-actor opposition challenges only to owning peers (plus `"All"` challenges to all peers), assigns ownership strictly from `PeerInfo.id`, routes replies against queued challenges back to `source_actor_id` when beating target while falling back inaccessible remote target hints to open visibility, and rejects unauthorized edits or rolls cleanly

#### Scenario: Reconnecting player submits offline draft for fast-forward or GM conflict resolution
- **WHEN** a strict actor owner reconnects with dirty cached drafts and submits `SubmitActorDraft` against `base_rev`, OR a non-owner / unowned peer submits `SubmitActorDraft`
- **THEN** unauthorized submissions are rejected, matching revisions fast-forward onto canonical SQLite storage with incremented `rev` and broadcast `ActorUpserted`, and diverged revisions queue a host conflict pending GM accept, three-way merge, or reject
