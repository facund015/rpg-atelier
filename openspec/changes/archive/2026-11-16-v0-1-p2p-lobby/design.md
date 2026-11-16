# Design

## Context

See `proposal.md` and `vault/10-Decisions/DEC-004 Hosting and Networking.md`, `DEC-006 MVP v0.1 Scope.md`, `DEC-009 State Authority and Offline Drafts.md`, and `DEC-010 Asset Sync and Caching.md`. Currently `atelier-net` exports only `ALPN_PROTOCOL`, `atelier-core` owns synchronous `rusqlite` persistence, and `atelier-app` runs an immediate-mode `eframe` UI loop on the main thread.

## Goals / Non-Goals

**Goals:**
- Provide cloudless GM-hosted QUIC sessions (`iroh` 1.4 with `presets::N0` NAT traversal and relay fallback) plus `iroh-blobs` (`0.105`) map asset transfers inside `atelier-net`.
- Keep `rusqlite::Connection` single-threaded inside `atelier-app` on the GM host while running async `iroh` tasks on a dedicated `tokio` runtime bridged via channels and `egui::Context::request_repaint()`.
- Enforce GM authority at the host protocol handler and UI layer: players move tokens and roll dice, while only the GM alters scene grids, map assets, token creation/deletion, or canonical logs.
- Cache player-downloaded map assets on disk by BLAKE3 hash with strict hash verification and LRU byte-cap eviction.

**Non-Goals:**
- Offline player character sheet drafts and diff-merge UI (character sheets are post-v0.1 per `DEC-006` and `DEC-008`).
- Peer-to-peer swarm seeding among players (marked `proposed` in `DEC-010`; v0.1 transfers assets directly from GM host to each player).
- Automatic reconnection or multi-host migration when the GM closes the lobby.

## Decisions

### 1. Wire Framing & Serialization (`atelier-net` + `atelier-core`)
- **Choice**: Derive `serde::Serialize` and `serde::Deserialize` on `atelier-core` domain structs (`CampaignMetadata`, `SceneRecord`, `TokenRecord`, `LogEntry`, `GridKind`). Encode control/state messages (`WireMessage`) over a persistent bidirectional `iroh` QUIC stream per peer using `u32` big-endian length-prefixed JSON frames (`serde_json`).
- **Rationale**: Zero duplicate DTO structs, compact frames for small tabletop messages, and straightforward cross-platform debugging.
- **Alternative rejected**: Maintaining separate network DTO types (adds boilerplate) or raw unframed streams (unsafe message boundaries).

### 2. Invite Ticket Encoding (`atelier-net`)
- **Choice**: Serialize the host's `iroh::EndpointAddr` with `serde_json` and encode as an uppercase/lowercase hex string prefixed with `atelier1:` (`InviteTicket`).
- **Rationale**: Requires zero extra base64/bech32 crates (`ponytail`), survives chat/Discord copy-paste with no whitespace, and fails cleanly on invalid prefixes or corrupt payloads.
- **Alternative rejected**: Requiring users to type raw node IDs plus relay URLs separately.

### 3. Single-Threaded GM State + Async `tokio` Runtime Bridge (`atelier-app` + `atelier-net`)
- **Choice**: Own a background `tokio::runtime::Runtime` inside `atelier-net::NetBridge`. The UI thread sends `HostCommand` / `ClientCommand` via `tokio::sync::mpsc::UnboundedSender` and polls `std::sync::mpsc::Receiver<NetEvent>` every frame (`ctx.request_repaint()` called from async tasks whenever an event arrives).
- **Rationale**: Avoids `Mutex<Connection>` locking in `atelier-core` and keeps UI rendering completely non-blocking during NAT hole-punching and blob downloads.
- **Alternative rejected**: Blocking `eframe::App::update` on async futures or driving `rusqlite` from async worker threads.

### 4. On-Demand `iroh-blobs` Transfer & Bounded Disk LRU Cache (`atelier-net`)
- **Choice**: On the GM host, publish active-scene map bytes into `iroh_blobs::store::mem::MemStore` served via `BlobsProtocol` on the same `iroh::protocol::Router`. On player clients, check `LruDiskCache` (default 512 MiB cap under OS local data/temp cache directory) before dialing `iroh_blobs::ALPN` to fetch the BLAKE3 hash; verify `blake3::hash(&bytes)` on arrival and evict least-recently-used entries when exceeding `max_bytes`.
- **Rationale**: Avoids re-downloading unchanged battlemaps across sessions (`DEC-010`) and keeps active-scene startup fast.
- **Alternative rejected**: Pushing raw image bytes inline inside JSON state snapshots (blocks the control stream and wastes bandwidth on reconnects).

### 5. GM Authority & Player Permissions
- **Choice**: Players send `ClientRequest::MoveToken { token_id, x, y }` and `ClientRequest::RollDice { expression }`. The GM host validates the token exists (or evaluates the dice roll), writes to SQLite `CampaignStore`, and broadcasts `ServerBroadcast::TokenMoved` / `ServerBroadcast::LogAppended` to all peers (including the sender). Administrative requests are not exposed in `ClientRequest`.
- **Rationale**: Eliminates split-brain state and guarantees all dice rolls use a single authoritative host log (`REQ-002`, `DEC-009`).

## Risks / Trade-offs

- **NAT traversal / local loopback tests** -> `iroh` integration tests between two local endpoints (`Host` + `Client` on loopback/memory lookup or local `EndpointAddr`) verify real QUIC handshake, state sync, and blob fetch without external relays, while real home-NAT traversal relies on `presets::N0`.
- **Large map downloads blocking UI** -> Blob fetch runs on a background Tokio task and updates the scene texture asynchronously once cached.
- **Host disconnect mid-drag** -> Client clears live session state with a status message rather than mutating local data.
