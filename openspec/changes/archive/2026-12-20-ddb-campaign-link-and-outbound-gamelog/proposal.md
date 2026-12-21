# Proposal

## Why

Phase 3 delivered opt-in D&D Beyond authentication, private character fetching, and outbound sheet write-backs (`DEC-014`). However, campaigns cannot yet store a D&D Beyond campaign link, and dice rolls made in RPG Atelier do not appear in the player's D&D Beyond Game Log. Phase 4 closes this gap so tables using `"dnd5e"` with D&D Beyond see their RPG Atelier rolls mirrored live in the D&D Beyond Game Log without keeping an extra browser tab open.

## What Changes

- Persist an optional `ddb_campaign_id` field on `CampaignMetadata` and upgrade the campaign SQLite schema from version 13 to version 14 (`migrate_v13_to_v14`, `set_ddb_campaign_id`).
- Add `normalize_dndbeyond_campaign_id` to validate numeric campaign IDs and trusted D&D Beyond campaign URLs (`/campaigns/<id>`, `/campaigns/join/<id>`).
- Add `ServerBroadcast::CampaignMetadataUpdated` to replicate live campaign link/unlink changes to connected peers, and peer-targeted `ServerBroadcast::RollFulfilled` so the GM host delivers authoritative roll results solely to the rolling player peer.
- Add a clean-room `GameLogEvent` and `RollRequest` serializer (`crates/atelier-core/src/importers/ddb_gamelog.rs`) that converts `atelier-core::dice` `RollOutcome` and parsed `ExprNode` trees into D&D Beyond `diceNotation` payloads using `source: "rpg-atelier"` (never `"avrae"`), enforcing `count == dice.len()` whenever dice are filtered and preserving exact roll totals.
- Add a feature-gated (`ddb-auth`) non-blocking outbound Game Log client and dispatcher (`crates/atelier-net/src/ddb_gamelog.rs`) posting `dice/roll/fulfilled` events to `https://game-log-rest-live.dndbeyond.com/v1/postMessage` with in-memory bearer authentication and a single `401` refresh retry, plus an asynchronous `spawn_fetch_active_campaigns` helper in `crates/atelier-net/src/dndbeyond.rs`.
- Add GM Campaign Link UI in the `"dnd5e"` Play tab (one-click `active-campaigns` picker when signed in, manual campaign ID/URL fallback, unlink button, and a dismissible auto-prompt banner when a linked vault character carries `dndbeyond_source.campaign_id`), plus a compact auto-prompt banner in the GM Characters tab and read-only link status in the D&D Beyond Account modal.
- Wire outbound `dice/roll/fulfilled` posting from the rolling peer on `RollDice`, `RollActorCheck` (including pending saves), `ExecuteActorAction` (attack to-hit and damage/crit, save damage, direct damage/healing), and single-actor `RollActorInitiative` whenever `ddb_campaign_id` is set and the rolling peer is signed in. Use `messageScope: "userId"` for GM rolls on actors whose active-scene tokens are all hidden from players and `messageScope: "gameId"` otherwise.

### Out of Scope

- Inbound Game Log WebSocket (`tokio-tungstenite`), background polling fallback, `ClientRequest::SubmitExternalRoll`, and inbound sheet sync (Phase 5).
- Bulk GM "Roll All" scene initiative posting (skipped to avoid HTTP rate-limit bursts).
- Any spoofing of `source: "avrae"`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `campaign-storage`: Persist optional `ddb_campaign_id` on `campaigns` and `CampaignMetadata` across schema migration v13 to v14.
- `p2p-lobby`: Synchronize live `CampaignMetadataUpdated` broadcasts to all peers and route host-authoritative `RollFulfilled` payloads exclusively to the rolling player peer.
- `dndbeyond-importer`: Add D&D Beyond campaign URL normalization and linking UI, clean-room `GameLogEvent`/`RollRequest` dice serialization, and non-blocking outbound `dice/roll/fulfilled` posting from the rolling peer.

## Impact

- **`atelier-core`**: `campaign.rs` (schema v14, `CampaignMetadata.ddb_campaign_id`, `migrate_v13_to_v14`, `set_ddb_campaign_id`), `importers/dndbeyond.rs` (`normalize_dndbeyond_campaign_id`), `importers/mod.rs`, new `importers/ddb_gamelog.rs`. Existing `CampaignMetadata` literals in tests across workspace crates updated for the new optional field.
- **`atelier-net`**: `protocol.rs` (`ServerBroadcast::CampaignMetadataUpdated`, `ServerBroadcast::RollFulfilled`), `session.rs` (broadcast and peer-targeted routing), `dndbeyond.rs` (`spawn_fetch_active_campaigns` and `pub(crate)` HTTP helper reuse), `lib.rs`, new `ddb_gamelog.rs` (gated on `ddb-auth`).
- **`atelier-app`**: `main.rs` (GM campaign link UI, modal status, roll outcome capture for damage/healing/initiative, outbound posting triggers for local GM and remote Player rolls).
- **Dependencies**: Zero new crates added. RFC 4122 UUIDv4 generation uses `rand` already in `atelier-core`. `--no-default-features` continues to compile cleanly with no warnings.
