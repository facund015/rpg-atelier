# Proposal

## Why

Currently, every time a Game Master restarts hosting, `iroh` generates an ephemeral keypair and serializes its full `EndpointAddr` JSON into a ~400-character `atelier1:` string, forcing players to copy and paste a brand-new long ticket every session. Persisting each campaign's `SecretKey` in SQLite, using the ~52-character `EndpointId` directly as the Lobby ID, and saving joined lobbies locally on the player client enables one-click rejoining without any central server.

## What Changes

- Upgrade `atelier-core` SQLite campaign storage to schema v3 (with automatic migration from v1 and v2) to persist a 32-byte `host_secret_key` per campaign.
- Update `atelier-net` host binding to reuse the campaign's persisted `SecretKey`, shorten shareable Lobby IDs to the ~52-character `EndpointId` string (while retaining optional `atelier1:` ticket parsing for offline/loopback fallback), and connect directly by `EndpointId` via `iroh` N0 discovery.
- Add a local `SavedLobbiesStore` (`saved_lobbies.json`) on player clients recording `{ campaign_name, lobby_id, nickname, last_joined_at }` upon successful join.
- Update `atelier-app` lobby UI to show the short persistent Lobby ID with `Copy ID` on host and a `Saved Lobbies` list with one-click `Join` and `Remove` actions for players.

## Capabilities

### New Capabilities

### Modified Capabilities
- `campaign-storage`: Persist a 32-byte campaign host key and migrate v1/v2 databases safely to schema v3 without losing existing campaign data.
- `p2p-lobby`: Use persistent per-campaign host identity and compact `EndpointId` lobby IDs, plus store joined lobbies locally for one-click player reconnection.
- `desktop-shell`: Display the short persistent Lobby ID on host and provide a Saved Lobbies list for one-click player rejoining without re-entering an ID.

## Impact

- Modifies `crates/atelier-core/src/campaign.rs` (schema v3 migration, `host_secret_key` column/generation, `CampaignMetadata`).
- Modifies `crates/atelier-net/src/protocol.rs`, `crates/atelier-net/src/session.rs`, and adds `crates/atelier-net/src/lobbies.rs` (`SavedLobbiesStore`).
- Modifies `crates/atelier-app/src/main.rs` (passes campaign `host_secret_key` to `NetBridge`, saves joined lobby on `ClientConnected`, renders Saved Lobbies list).
