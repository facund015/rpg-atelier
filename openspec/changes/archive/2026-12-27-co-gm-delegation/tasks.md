# Tasks

## 1. Campaign Storage & Shared Conflict Types (`atelier-core`)

- [x] 1.1 Bump `SCHEMA_VERSION` from `15` to `16` in `crates/atelier-core/src/campaign.rs`, add the `co_gms` table (`peer_id`, `nickname`, `granted_at`) with automatic v1–v15 -> v16 migration, add `CoGmRecord`, `grant_co_gm`, `revoke_co_gm`, `list_co_gms`, and `update_co_gm_nickname` (rejecting blank and `"gm"` peer IDs), move `PendingDraftConflict` and `DraftResolution` into `atelier_core::campaign` with `Serialize`/`Deserialize`, and verify `cargo test -p atelier-core` passes including new v16 migration and Co-GM CRUD tests.

## 2. P2P Protocol & Session Delegation (`atelier-net`)

- [x] 2.1 Extend `crates/atelier-net/src/protocol.rs` with `PeerInfo.is_co_gm` (`#[serde(default)]`), `ClientRequest::GmAction(Box<GmActionRequest>)`, `ServerBroadcast::SnapshotReplaced`, `ServerBroadcast::DraftConflictsUpdated`, `AssetUploadHeader`/`AssetUploadTarget`/`AssetUploadAck`, and serde backward-compatibility tests; verify `cargo test -p atelier-net --lib protocol::tests` passes.
- [x] 2.2 Update `crates/atelier-net/src/session.rs` to track `co_gm_ids` and `draft_conflicts` in `HostShared`, add `HostCommand::SetCoGm`, `UpdateDraftConflicts`, and `RejectPeer`, implement role-aware `snapshot_for_peer(..., is_co_gm)` and per-peer `broadcast_server_message` routing (always stripping `co_gms`/host secrets), enforce `is_co_gm` on `GmAction` and relaxed actor/token checks (keeping `SetActorVaultLinked` and `SubmitActorDraft` strict-owner-only), push live `SnapshotReplaced` + `DraftConflictsUpdated` on Promote/Revoke, and verify new `atelier-net` tests pass for reconnect persistence, live resync, and immediate revoke blocking.

## 3. Multiplexed QUIC Bi-Stream Asset Uploads (`atelier-net`)

- [x] 3.1 Add client-side `ClientCommand::UploadAsset` and host-side secondary `accept_bi()` upload stream loop in `crates/atelier-net/src/session.rs` enforcing pre-read and post-read `is_co_gm` checks, size caps (`32 MiB` battlemap / `5 MiB` token portrait), BLAKE3 verification, off-executor `prepare_map_image`/`prepare_token_image`, `NetEvent::RemoteAssetUpload` reply ack framing, and unit/integration tests covering valid Co-GM map/portrait uploads and unauthorized/oversized/hash-mismatched rejections; verify `cargo test -p atelier-net` passes.

## 4. Host-Side Delegation Handlers (`atelier-app`)

- [x] 4.1 Wire `co_gms` loading on campaign open and `start_host` in `crates/atelier-app/src/main.rs`, add Host-only `grant_co_gm`/`revoke_co_gm` (updating SQLite and sending `HostCommand::SetCoGm`), refresh saved Co-GM nickname on reconnect, broadcast `HostCommand::UpdateDraftConflicts` whenever `pending_draft_conflicts` changes, handle `NetEvent::RemoteGmAction` (re-checking `is_co_gm`, delegating to existing host helpers, rejecting Host-only requests) and `NetEvent::RemoteAssetUpload` (persisting asset, publishing blob, updating snapshot, broadcasting), and verify targeted host handler tests pass.

## 5. Co-GM Client Routing, Role UI & Live Transition Cleanup (`atelier-app`)

- [x] 5.1 Introduce `is_host()`, `is_remote_co_gm()`, and `has_gm_access()` helpers in `crates/atelier-app/src/main.rs`, route all remote Co-GM mutations (scenes, maps, placements, tokens, actor create/owner/delete/currency, draft conflict resolution, initiative, GM opposition, compendium remove, map/token image uploads) through `ClientRequest::GmAction` and `ClientCommand::UploadAsset` while keeping Co-GM camera local and D&D Beyond outbound writes strictly owner-scoped, fetch remote map thumbnails via `ClientCommand::FetchAsset` when Co-GM opens the Maps popup, and handle `SnapshotReplaced`/`DraftConflictsUpdated` with live UI cleanup on revoke (closing Maps/Scenes/defaults popups, clearing placement selection and draft conflicts, showing toast).
- [x] 5.2 Add the `CO-GM` HUD pill and `Co-GM` peer badge, Host-only `Promote`/`Revoke` buttons in `Lobby Peers` plus offline saved Co-GMs revoke controls, keep `Host Lobby`/`Stop`/`Copy ID`, `Main Menu`, `Promote`/`Revoke`, and `ddb_campaign_id` strictly Host-only, update the Launcher `Player / Co-GM` role selector copy to describe Host-granted delegation, and verify headless UI tests pass for Launcher copy, live Promote/Revoke UI transitions, delegated controls visibility, and Host-only hiding.

## 6. Integration Verification

- [x] 6.1 Run `cargo test -p atelier-core`, `cargo test -p atelier-net`, `cargo test -p atelier-app`, and `cargo check --workspace --no-default-features` and verify zero test failures and zero compiler warnings.

## Workflow follow-up

- Sync delta specs to `openspec/specs/` and archive `co-gm-delegation` after implementation and review pass.
- Commit on `feat/issue-107-co-gm-delegation`, push, and open a PR onto `main` with `Closes #107`.
