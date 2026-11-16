# Design

## Context

See `proposal.md` and `openspec/specs/p2p-lobby/spec.md`, `openspec/specs/campaign-storage/spec.md`, `openspec/specs/desktop-shell/spec.md`. Currently `HostSession` binds `Endpoint::bind(presets::N0)` with an ephemeral keypair and emits a ~400-character `atelier1:` JSON-hex `EndpointAddr` string, while players have no saved lobby bookmarks.

## Goals / Non-Goals

**Goals:**
- Persist a 32-byte Ed25519 host secret key inside each campaign's SQLite database (`campaigns.host_secret_key`), migrating schema v1 and v2 databases cleanly to v3.
- Keep the host secret key strictly local on the GM's machine (`CampaignStore::host_secret_key()`), never serializing it inside `CampaignSnapshot` or `Welcome` messages.
- Emit the compact ~52-character `endpoint.id()` string as the shareable Lobby ID on `presets::N0` hosts while supporting both compact `EndpointId` strings and `atelier1:` fallback tickets on `join_lobby`.
- Persist joined lobbies in a local JSON file (`saved_lobbies.json` alongside the player asset cache) for one-click rejoining.

**Non-Goals:**
- Central directory/rendezvous servers for 6–8 character human room codes (violates `REQ-005` cloudless constraint).
- Changing the `iroh-blobs` transfer protocol or `LruDiskCache` behavior.

## Decisions

### 1. Schema v3 Host Key Isolation (`atelier-core`)
- **Choice**: Bump `SCHEMA_VERSION` to `3`. Add `host_secret_key BLOB` to `campaigns` (populated with 32 cryptographically random bytes from `rand::thread_rng()` on create and during `v2 -> v3` migration). Expose `CampaignStore::host_secret_key(&self) -> Result<[u8; 32], StorageError>` rather than adding the key field to `CampaignMetadata`.
- **Rationale**: Prevents accidental serialization of the GM's private `SecretKey` into `CampaignSnapshot` / `WireMessage::Welcome` sent to players.
- **Alternative rejected**: Adding `host_secret_key` onto `CampaignMetadata` with `#[serde(skip)]` (risks zeroed default keys on deserialization and mixes secret state into public metadata).

### 2. Persistent `Endpoint` Binding & Dual Lobby Target Parsing (`atelier-net`)
- **Choice**: Pass `host_secret_key: [u8; 32]` to `NetBridge::start_host(...)` and build the host endpoint via `Endpoint::builder(preset).secret_key(SecretKey::from_bytes(&host_secret_key)).bind().await`. Emit `endpoint.id().to_string()` as the Lobby ID. Define `InviteTarget::{Id(EndpointId), Addr(EndpointAddr)}` so `parse_lobby_target` accepts both compact `EndpointId` strings and legacy `atelier1:` tickets.
- **Rationale**: `presets::N0` includes DNS/Pkarr address discovery so dialing `EndpointId` works across IP/relay changes, while preserving `atelier1:` keeps loopback/LAN fallback intact.
- **Alternative rejected**: Replacing `atelier1:` entirely (would break direct socket-address dialing in environments without DNS/Pkarr discovery).

### 3. Local Saved Lobbies Bookmark Store (`atelier-net`)
- **Choice**: Add `crates/atelier-net/src/lobbies.rs` (`SavedLobby { campaign_name, lobby_id, nickname, last_joined_at }`, `SavedLobbiesStore`) reading/writing `saved_lobbies.json` in `default_lobbies_path()` (sibling to `LruDiskCache::default_cache_dir()`). Deduplicate by `lobby_id`, sort most-recent first, and expose `upsert` and `remove`.
- **Rationale**: Zero extra dependencies (`serde_json` already in `atelier-net`) and persists cleanly across client restarts.

### 4. Desktop Shell Integration (`atelier-app`)
- **Choice**:
  - Host bar displays `Lobby ID:` (the persistent ~52-char `EndpointId`) + `Copy ID`.
  - When `snapshot.is_none()` and not hosting/connecting, the central empty state and top join bar display `Saved Lobbies` with one-click `Join` and `Remove` buttons alongside the `Nickname` / `Lobby ID` manual inputs.
  - On `NetEvent::ClientConnected`, store the `lobby_id` (saved from pending join) and `snapshot.metadata.name` into `SavedLobbiesStore`.

## Risks / Trade-offs

- **Offline LAN without internet DNS/Pkarr** -> `EndpointId`-only dialing depends on n0 DNS/Pkarr; users on isolated LANs can still paste an `atelier1:` address ticket if needed, or mDNS discovery can be added later.
- **Copying campaign `.sqlite` files** -> Because `host_secret_key` lives inside the campaign DB, moving the `.sqlite` file to a new GM PC preserves the exact Lobby ID (intended), whereas duplicating a `.sqlite` file creates two files with the same key unless a "Regenerate ID" action is added later.
