# Spec Delta

## ADDED Requirements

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
