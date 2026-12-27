# Proposal

## Why
The `Player / Co-GM` role selector and `desktop-shell` specification currently advertise Co-GM delegation as a planned future capability, leaving the Host to manage every scene, map, token, monster, initiative turn, and offline draft conflict alone (GitHub issue #107). Implementing Host-granted, campaign-persisted Co-GM delegation per `DEC-017` lets trusted peers co-run sessions while preserving single-Host ownership of SQLite storage, lobby hosting, the Co-GM roster, and external account links.

## What Changes
- **Campaign storage (`atelier-core`)**:
  - Upgrade SQLite campaign schema from v15 to v16 with a `co_gms` table storing `peer_id`, `nickname`, and `granted_at`.
  - Add `CoGmRecord`, `grant_co_gm`, `revoke_co_gm`, and `list_co_gms` on `CampaignStore`, rejecting blank or `"gm"` peer IDs.
  - Move `PendingDraftConflict` and `DraftResolution` into `atelier_core::campaign` with `Serialize`/`Deserialize` so host and Co-GM clients share the exact types.
- **P2P protocol & session authority (`atelier-net`)**:
  - Add `is_co_gm: bool` (with `#[serde(default)]`) to `PeerInfo`.
  - Add `ClientRequest::GmAction(GmActionRequest)` covering scenes, map library, placed maps, tokens, actors (create, update including `gm_only`, reassign owner, delete, currency grant), draft conflict resolution, initiative, GM opposition queue, and non-derived compendium snapshots.
  - Add `ServerBroadcast::SnapshotReplaced` and `ServerBroadcast::DraftConflictsUpdated` plus `HostCommand::SetCoGm`, `HostCommand::UpdateDraftConflicts`, and `HostCommand::RejectPeer`, and matching `NetEvent` variants.
  - Add role-aware `snapshot_for_peer(..., is_co_gm)` (always stripping `co_gms` / host secrets from remote peers) and per-peer broadcast routing for hidden tokens, exact HP bars, actors, unsanitized initiative, and GM opposition queue.
  - Add a dedicated multiplexed QUIC bidirectional stream upload protocol on the existing peer `Connection` for Co-GM battlemaps (`<= 32 MiB`) and token portraits (`<= 5 MiB`), with pre-read and post-read `is_co_gm` checks, BLAKE3 verification, host-side normalization, blob publishing, and ack framing.
- **Desktop client & Host UI (`atelier-app`)**:
  - Split authority checks into `is_host()`, `is_remote_co_gm()`, and `has_gm_access()`.
  - Unlock full GM gameplay/encounter/actor/compendium/map/scene controls when `has_gm_access()` is true, routing remote Co-GM mutations through `ClientRequest::GmAction` and `ClientCommand::UploadAsset`.
  - Keep hosting (`Host Lobby`/`Stop`/`Copy ID`), `Main Menu`, Co-GM `Promote`/`Revoke` (connected peers and offline saved Co-GMs), and the campaign D&D Beyond link (`ddb_campaign_id`) strictly Host-only.
  - Add `CO-GM` HUD pill and `Co-GM` peer badge, update Launcher `Player / Co-GM` copy to reflect live Host-granted delegation, fetch remote map thumbnails via `FetchAsset`, and cleanly close GM popups/selections on live revocation.

## Capabilities
- **New Capabilities**: None.
- **Modified Capabilities**:
  - `campaign-storage`: Persist delegated Co-GM peer IDs across schema v16 migration.
  - `p2p-lobby`: Delegate and revoke Co-GM permissions with live snapshot resync and host enforcement, and accept Co-GM map and token image uploads over multiplexed peer streams.
  - `desktop-shell`: Update the `Player / Co-GM` Launcher wording and surface Co-GM role indicators, Host grant/revoke controls, and delegated workspace UI.

## Impact
- **Affected crates**: `crates/atelier-core/src/campaign.rs`, `crates/atelier-net/src/protocol.rs`, `crates/atelier-net/src/session.rs`, and `crates/atelier-app/src/main.rs`.
- **Compatibility**: Backward-compatible schema migration (v1–v15 -> v16 starts with zero Co-GMs) and serde defaults on `PeerInfo.is_co_gm`.
- **Out of Scope**: Cloud relays or servers, Host migration/failover, Co-GM promoting/revoking other peers (including themselves), sharing `host_secret_key` or SQLite files, and sharing Host D&D Beyond credentials or triggering outbound D&D Beyond writes for another peer's strictly owned character.
