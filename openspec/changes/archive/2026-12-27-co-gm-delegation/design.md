# Design: Co-GM Delegation in GM-Hosted Lobbies

## Context
RPG Atelier uses a GM-authoritative `iroh` star topology (`DEC-004`, `DEC-009`) where the Host desktop app owns the campaign SQLite database (`SCHEMA_VERSION = 15`), `host_secret_key`, and `iroh-blobs` asset store. Today `atelier-net` models only binary roles (`is_gm` on the host, `is_gm: false` on every remote peer), and `atelier-app` gates almost all GM functionality behind `!self.is_remote_player`. Issue #107 and `DEC-017` introduce Host-granted, campaign-persisted Co-GM delegation with full gameplay/actor/conflict parity and Co-GM asset uploads, while keeping hosting, SQLite lifecycle, role management, and external D&D Beyond account links strictly Host-only.

## Goals / Non-Goals
**Goals:**
- Persist delegated Co-GM peer IDs (`EndpointId`) in SQLite schema v16 so promoted peers keep Co-GM access across reconnects and restarts until revoked by the Host.
- Provide full GM gameplay, actor, encounter, draft-conflict, and compendium parity for promoted Co-GMs without bypassing Host authority.
- Allow Co-GMs to upload new battlemaps (`<= 32 MiB`) and token portraits (`<= 5 MiB`) directly to the Host over the existing authenticated QUIC `Connection`.
- Resync visibility, broadcasts, and UI immediately on live Promote and Revoke.
- Keep `ddb-auth` credentials and outbound write-backs strictly isolated per peer.

**Non-Goals:**
- No cloud relays, shared multi-writer SQLite files, or Host migration/failover.
- No Co-GM promoting or revoking peers (including themselves).
- No sharing of `host_secret_key`, `co_gms`, or Host D&D Beyond tokens/campaign links.

## Decisions

### 1. Campaign SQLite Schema v16 & Shared Conflict Types (`atelier-core`)
- Add `co_gms` table in `crates/atelier-core/src/campaign.rs` (`SCHEMA_VERSION = 16`):
  ```sql
  CREATE TABLE IF NOT EXISTS co_gms (
      peer_id TEXT PRIMARY KEY,
      nickname TEXT NOT NULL,
      granted_at INTEGER NOT NULL
  );
  ```
- Add `CoGmRecord { peer_id, nickname, granted_at }` and store methods:
  - `grant_co_gm(&self, peer_id: &str, nickname: &str, granted_at: i64) -> Result<CoGmRecord, CampaignError>` (rejects blank IDs and `"gm"`).
  - `revoke_co_gm(&self, peer_id: &str) -> Result<bool, CampaignError>`
  - `list_co_gms(&self) -> Result<Vec<CoGmRecord>, CampaignError>`
  - `update_co_gm_nickname(&self, peer_id: &str, nickname: &str) -> Result<(), CampaignError>` (refreshes nickname on reconnect without altering `granted_at`).
- Migration path: v1–v15 -> v16 creates `co_gms` empty (`IF NOT EXISTS`) and leaves all existing tables untouched.
- Lift `PendingDraftConflict` and `DraftResolution` from `atelier-app` into `atelier_core::campaign` with `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]` so host and Co-GM share one canonical representation without duplication.

### 2. Protocol Extensions (`atelier-net/src/protocol.rs`)
- Add `#[serde(default)] pub is_co_gm: bool` to `PeerInfo` (backward compatible with legacy serialized frames).
- Add `ClientRequest::GmAction(Box<GmActionRequest>)` covering delegated GM operations:
  - **Scenes**: `CreateScene`, `SelectActiveScene`, `RenameScene`, `DeleteScene`.
  - **Maps & placements**: `AddMapToScene`, `RemovePlacement`, `ReorderPlacement`, `UpdatePlacement`, `RenameMap`, `UpdateMapDefaults`, `DeleteMap`.
  - **Tokens**: `SpawnToken`, `SpawnActorToken`, `UpdateToken`, `ClearTokenImage`, `SetTokensVisibility`, `DeleteToken`.
  - **Actors & conflicts**: `CreateActor { name, sheet_json, owner_peer_id }`, `SetActorOwner`, `DeleteActor`, `ResolveDraftConflict { actor_id, resolution }`, `GrantCurrency { to_actor_id, amount }`.
  - **Initiative**: `EnrollSceneTokens`, `EnrollAllPcs`, `EnrollActor`, `AddCustomInitiative`, `RollAllInitiative`, `SortInitiative`, `StepInitiative { forward }`, `StartEncounter`, `EndEncounter`, `ClearInitiative`, `UpdateInitiativeEntry`, `RemoveInitiativeEntry`.
  - **GM opposition**: `RaiseOpposition`, `AnswerOpposition`, `RemoveOpposition`, `ClearOpposition`.
  - **Compendium**: `RemoveCompendiumSnapshot { snapshot_id }`.
  - *(Note: `UpsertCompendiumSnapshot` already exists and rejects `campaign-characters` snapshots on the host.)*
- Add server broadcasts:
  - `ServerBroadcast::SnapshotReplaced { snapshot: Box<CampaignSnapshot>, active_assets: Vec<AssetRef>, token_assets: Vec<AssetRef>, role_is_co_gm: bool }` — atomic full-state swap pushed on live Promote or Revoke.
  - `ServerBroadcast::DraftConflictsUpdated { conflicts: Vec<PendingDraftConflict> }` — pushed only to connected Co-GMs (empty vec on revoke).
- Add `HostCommand` variants:
  - `SetCoGm { peer_id: String, is_co_gm: bool }` — updates `HostShared.co_gm_ids`, refreshes connected peer `PeerInfo`, broadcasts `PeerListUpdated`, and pushes role-scoped `SnapshotReplaced` + `DraftConflictsUpdated` to the affected peer if connected.
  - `UpdateDraftConflicts(Vec<PendingDraftConflict>)` — stores latest pending conflicts on `HostShared` and forwards to currently connected Co-GMs.
  - `RejectPeer { peer_id: String, reason: String }` — sends `ServerBroadcast::Rejected` to a specific peer (for invalid or disallowed requests).
- Add `NetEvent` variants: `RemoteGmAction { peer_id, action }`, `RemoteAssetUpload { peer_id, header, bytes, reply }`, and `AssetUploadResult`.

### 3. Role-Aware Host State & Immediate Enforcement (`atelier-net/src/session.rs`)
- Track `co_gm_ids: RwLock<HashSet<String>>` and `draft_conflicts: RwLock<Vec<PendingDraftConflict>>` inside `HostShared`, seeded when `start_host` starts.
- Never place `co_gms` or `host_secret_key` into `CampaignSnapshot` sent over the wire; remote peers only see `PeerInfo.is_co_gm` on the peer list.
- Replace `snapshot_for_peer(snap, peer_id)` with `snapshot_for_peer(snap, peer_id, is_co_gm)`:
  - When `is_co_gm == true`: return full `tokens` (including hidden tokens), exact `health_bar`, all `actors`, unsanitized `initiative`, and full `opposition_queue` (including `target_is_gm`).
  - When `is_co_gm == false`: keep existing strict player filtering unchanged.
- Update `broadcast_server_message` to inspect each recipient's live `co_gm_ids` membership:
  - `ActorUpserted` -> send full actor to Co-GMs and owners; `ActorDeleted` to unauthorized players.
  - `TokenCreated` / `TokenUpdated` / `TokenMoved` -> send hidden tokens and exact HP bars to Co-GMs; keep hidden tokens omitted/deleted and HP bars sanitized for players.
  - `ChallengeQueueUpdated` -> send full queue to Co-GMs; filtered queue to players.
  - `InitiativeUpdated` -> send unsanitized initiative to Co-GMs; sanitized initiative to players.
- Host request gate in `AtelierProtocol::accept`:
  - `ClientRequest::GmAction(_)` checks `self.shared.is_co_gm(&peer_id).await` synchronously; if false, sends `ServerBroadcast::Rejected { reason: "Co-GM permission required" }` immediately without forwarding to `AtelierApp`.
  - Existing actor/token requests (`MoveToken`, `UpdateActorSheet`, `RollActorCheck`, `ExecuteActorAction`, `RollActorInitiative`, `EndActorTurn`, `TransferInventory`) allow access when `is_actor_owner(id, peer_id) || is_co_gm(peer_id)` — keeping `SetActorVaultLinked` and `SubmitActorDraft` strict-owner-only so a Co-GM never hijacks another player's offline vault sync link.
  - `AtelierApp` re-checks `self.is_co_gm_peer(&peer_id)` inside `handle_net_event` for `RemoteGmAction` and `RemoteAssetUpload` as defense in depth against races with `Revoke`.

### 4. Multiplexed QUIC Bi-Stream Asset Uploads (`atelier-net`)
- Avoids reverse `iroh-blobs` NAT traversal and prevents head-of-line blocking on the JSON control stream.
- Protocol on a new client-opened bi-stream (`conn.open_bi()`), distinguished from the primary control stream by opening message tag or dedicated stream acceptor loop in `AtelierProtocol::accept`:
  - Control stream remains the first `accept_bi()` stream per peer (preserving exact compatibility with existing tests and handshake).
  - Subsequent `accept_bi()` streams on the same authenticated `Connection` are routed to the upload handler loop (spawned alongside the control loop, cancelled cleanly on peer disconnect).
  - Upload stream framing:
    1. Client writes length-prefixed JSON `AssetUploadHeader { target: AssetUploadTarget, expected_blake3: String, byte_len: u64 }` where `AssetUploadTarget` is `MapLibrary { name: String, map_kind: MapKind, place_on_scene_id: Option<i64> }` or `TokenPortrait { token_id: i64 }`.
    2. Host reads header (bounded `<= 64 KiB`), checks `self.shared.is_co_gm(&peer_id).await` **before** reading payload bytes; if unauthorized, replies `AssetUploadAck::Err("Co-GM permission required")` and finishes the stream.
    3. Host checks `byte_len > 0` and cap (`32 MiB` for `MapLibrary`, `5 MiB` for `TokenPortrait`), reads exact `byte_len` bytes, checks `is_co_gm` again, and verifies `blake3::hash(&bytes) == expected_blake3`.
    4. Host runs `prepare_map_image` or `prepare_token_image` off the async executor via `tokio::task::spawn_blocking`, then forwards `NetEvent::RemoteAssetUpload` with a oneshot reply channel so `AtelierApp` persists to SQLite, publishes the blob via `iroh-blobs`, updates snapshot, broadcasts `MapUpserted`/`SceneUpdated` or `TokenUpdated`, and sends `AssetUploadAck::Ok { asset_hash }` back to the Co-GM.
- `ClientCommand::UploadAsset { header, bytes }` spawns a task on the client side using `conn.clone()` so UI never blocks.

### 5. Desktop App State Split & UI (`atelier-app/src/main.rs`)
- Replace implicit `!self.is_remote_player` checks with three clear helpers:
  - `is_host(&self) -> bool` (`!self.is_remote_player`)
  - `is_remote_co_gm(&self) -> bool` (`self.is_remote_player && self.local_peer_is_co_gm()`)
  - `has_gm_access(&self) -> bool` (`self.is_host() || self.is_remote_co_gm()`)
- **Host-only UI & logic** (`self.is_host()`):
  - `Host Lobby`, `Stop`, `Copy ID`, `Main Menu`, campaign SQLite opening/closing, `ddb_campaign_id` link/unlink/auto-prompt, and Co-GM `Promote` / `Revoke` buttons in `Lobby Peers` (plus a compact `Saved Co-GMs` section for offline promoted peer IDs with `Revoke`).
  - Persists `co_gms` updates on `grant_co_gm` / `revoke_co_gm`, loads `co_gms` on campaign open and passes initial IDs into `start_host`, and updates nickname in SQLite when a known Co-GM reconnects.
- **Delegated GM UI & routing** (`self.has_gm_access()`):
  - Scenes popup, Maps popup (remote Co-GM fetches map thumbnails on demand via `ClientCommand::FetchAsset` for uncached map hashes), Selected Map menu, Token spawning/editing/visibility/portrait upload/delete, `Add Monster` quick-spawn (sends `GmAction` to create actor + token using local pack/compendium), Characters tab (all actor filters, ownership selector, delete, currency grant, `PendingDraftConflict` resolution card), Initiative tab (full GM controls), GM Opposition card, and Compendium remove.
  - When `self.is_remote_co_gm()`, every mutating helper dispatches `ClientRequest::GmAction(...)` or `ClientCommand::UploadAsset { .. }` instead of accessing `self.store`.
  - Co-GM camera stays local (does not persist to host SQLite `camera_center_*`).
  - D&D Beyond outbound sync remains strictly gated on owning peer (`owner_peer_id == local_peer_id`), so a Co-GM editing another player's PC never pushes to the Co-GM's or Host's D&D Beyond account.
- **Live role transitions**:
  - `SnapshotReplaced { snapshot, active_assets, token_assets, role_is_co_gm }`: replaces `self.snapshot`, clears stale caches/selections if demoted, queues uncached active-scene/token assets, updates `CO-GM` / `PLAYER` pill, and pushes a local toast notification.
  - On demotion (`role_is_co_gm == false`): closes `maps_popup_open`, `scenes_popup_open`, `editing_map_defaults`, clears `selected_placement_id`, and clears `pending_draft_conflicts`.
- **Launcher copy**: Update the `Player / Co-GM` role card and caption from "planned for a future release" to explain that peers join as Player by default and unlock Co-GM controls when promoted by the campaign Host.

## Risks / Trade-offs
- **Race between `Revoke` and in-flight upload/GmAction**: Mitigated by dual `is_co_gm` checks (pre-read + post-read in `session.rs`, plus host-side check in `AtelierApp::handle_net_event`).
- **Large `GmAction` surface in `main.rs`**: Mitigated by routing through existing host helper functions inside `AtelierApp` rather than duplicating mutation logic.
- **Stale remote map thumbnails for Co-GM**: Mitigated by calling `ClientCommand::FetchAsset` for uncached map library hashes while the Maps popup is open (reusing the existing LRU disk cache and `AssetReady` decode path).
- **Backward compatibility with existing `iroh` tests**: Keeping the first `accept_bi()` stream as the control channel ensures every existing client/host test continues working unchanged.
- **Co-GM editing a PC with `sync_inbound` / `sync_outbound`**: Already isolated because `ddb_sync` checks strict ownership against the local vault character link; double-verified by keeping `SetActorVaultLinked` and `SubmitActorDraft` strict-owner-only.

## Migration Plan
Opening any schema v1–v15 campaign database automatically migrates it to v16 with an empty `co_gms` table. Older `PeerInfo` JSON lacking `is_co_gm` deserializes cleanly as `false`. No manual user migration is required.
