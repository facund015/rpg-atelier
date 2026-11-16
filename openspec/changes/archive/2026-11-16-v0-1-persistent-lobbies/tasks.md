# Tasks

## 1. Persistent Campaign Host Key (`atelier-core`)

- [x] 1.1 Bump `SCHEMA_VERSION` to `3` in `crates/atelier-core/src/campaign.rs`, persist a generated 32-byte `host_secret_key` per campaign, add v1/v2-to-v3 migration, expose `CampaignStore::host_secret_key()`, and verify unit tests cover key persistence across reopen and v2-to-v3 migration without exposing the key in `CampaignSnapshot`.

## 2. Compact Lobby IDs & Saved Lobbies Store (`atelier-net`)

- [x] 2.1 Update `crates/atelier-net/src/protocol.rs` and `session.rs` to bind hosts with the persisted `[u8; 32]` secret key, emit the compact `EndpointId` string as the default Lobby ID, and support `InviteTarget::{Id(EndpointId), Addr(EndpointAddr)}` in `parse_lobby_target`, verifying unit/integration tests cover persistent identical Lobby IDs across host restarts and both ID/ticket parsing.
- [x] 2.2 Implement `crates/atelier-net/src/lobbies.rs` (`SavedLobbiesStore`, `SavedLobby`) to persist, deduplicate, sort, and remove joined lobby bookmarks in JSON, verifying unit tests cover save, update-without-duplicate, ordering, and removal.

## 3. Desktop Shell Saved Lobbies & Compact ID UI (`atelier-app`)

- [x] 3.1 Update `crates/atelier-app/src/main.rs` to pass `store.host_secret_key()` when hosting, display the short persistent Lobby ID with `Copy ID`, save joined lobbies automatically upon `ClientConnected`, and render a `Saved Lobbies` list with one-click `Join` and `Remove` actions, verifying `cargo build -p atelier-app` and controller unit tests pass.

## 4. Integration Check

- [x] 4.1 Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` and verify zero warnings or test failures.
