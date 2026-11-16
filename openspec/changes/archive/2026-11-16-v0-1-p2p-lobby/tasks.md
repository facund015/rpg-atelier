# Tasks

## 1. Dependencies & Domain Serialization (`atelier-core`, `atelier-net`)

- [x] 1.1 Add `serde` (`derive`) to `atelier-core` domain structs (`GridKind`, `CampaignMetadata`, `SceneRecord`, `TokenRecord`, `LogEntry`, `CampaignSnapshot`) and add `iroh`, `iroh-blobs`, `tokio`, `serde`, and `serde_json` to workspace `Cargo.toml` and `crates/atelier-net/Cargo.toml`, verifying `cargo check --workspace` succeeds.

## 2. Wire Protocol, Invite Tickets, & Bounded LRU Asset Cache (`atelier-net`)

- [x] 2.1 Implement `InviteTicket` (`atelier1:` hex encoding/decoding of `iroh::EndpointAddr`), length-prefixed JSON `WireMessage` framing (`Hello`, `Welcome`, `ClientRequest`, `ServerBroadcast`, `PeerInfo`), and unit tests covering valid roundtrips, blank nicknames, and malformed tickets/frames.
- [x] 2.2 Implement `LruDiskCache` keyed by `blake3` hash with integrity verification on write and byte-cap LRU eviction, and verify unit tests cover cache hit reuse, corrupt hash rejection, and LRU eviction order.

## 3. Iroh Host/Client Engine & Blobs Sync (`atelier-net`)

- [x] 3.1 Implement `HostSession` and `ClientSession` using `iroh` (`Endpoint`, `Router`) and `iroh-blobs` (`MemStore`, `BlobsProtocol`) plus the async `NetBridge` channel interface, and verify an integration test connects two local endpoints, replicates token moves and dice log events, enforces GM-only admin boundaries, and fetches a map blob by BLAKE3 hash.

## 4. Desktop Shell P2P Lobby Integration (`atelier-app`)

- [x] 4.1 Integrate `NetBridge` into `crates/atelier-app/src/main.rs` with GM `Host Lobby` / `Stop Hosting` / `Copy Ticket` controls, Player `Nickname` + `Invite Ticket` + `Join Lobby` / `Leave Lobby` controls, connected peer list, live scene/token/log/map-blob updates, and role-based UI gating, verifying `cargo build -p atelier-app` succeeds.

## 5. Integration Check

- [x] 5.1 Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` and verify zero warnings or test failures across all crates.
