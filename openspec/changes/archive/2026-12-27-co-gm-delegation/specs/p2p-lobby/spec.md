# Spec Delta

## ADDED Requirements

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
