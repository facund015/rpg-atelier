# Spec Delta

## ADDED Requirements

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
