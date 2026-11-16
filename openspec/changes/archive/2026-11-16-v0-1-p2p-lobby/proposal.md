# Proposal

## Why

The application currently runs only locally for a single user, whereas the core Map-first v0.1 goal (`DEC-006`, `REQ-002`, `REQ-005`) requires a cloudless Game Master to host a live session directly from their desktop client so friends on macOS ARM, Windows 11, and Linux can join over P2P. Implementing `iroh` P2P session hosting, live state replication, and `iroh-blobs` map asset sync completes the v0.1 playable loop.

## What Changes

- Implement the P2P host and client engine in `atelier-net` using `iroh` (QUIC + NAT traversal + invite tickets) and `iroh-blobs` (BLAKE3 content-addressed asset transfer) (`DEC-004`, `DEC-010`).
- Define the wire protocol messages in `atelier-net` for session handshake (`Hello` / `Welcome`), full state sync (`CampaignSnapshot` state), live mutations (scene grid/map updates, token spawn/move/update/delete, dice rolls), and peer presence.
- Implement a bounded local LRU disk cache for player-downloaded map assets keyed by BLAKE3 hash (`DEC-010`).
- Wire a background async Tokio runtime bridge into `atelier-app` with GM `Host Lobby` / `Stop Hosting` controls, copyable invite tickets, Player `Join Lobby` controls, live canvas/log synchronization, and role-aware controls (GM controls scene/map/token admin; players move tokens and roll dice).

## Capabilities

### New Capabilities
- `p2p-lobby`: Cloudless GM-hosted P2P lobby lifecycle, invite ticket exchange, GM-authoritative live synchronization of scenes, tokens, and dice rolls, and bounded local LRU caching for `iroh-blobs` asset transfers.

### Modified Capabilities
- `desktop-shell`: Add GM lobby hosting and player join controls, invite ticket copy/paste UI, connected peers status, and live P2P sync integration into the battlemap workspace.

## Impact

- Adds `iroh` (`1.4`), `iroh-blobs` (`0.105`), `tokio`, `serde`, `postcard` (or `serde_json` for compact typed protocol frames), and `directories` (or standard local cache path) to `Cargo.toml` and `crates/atelier-net/Cargo.toml`.
- Updates `crates/atelier-core` structs (`SceneRecord`, `TokenRecord`, `LogEntry`, `CampaignMetadata`, `GridKind`) with `serde::Serialize`/`Deserialize` derives for clean wire serialization without duplicating types.
- Modifies `crates/atelier-app/src/main.rs` to drive a non-blocking background `tokio` runtime via `std::sync::mpsc` / `tokio::sync::mpsc` channels plus `ctx.request_repaint()`.
