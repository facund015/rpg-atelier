# Proposal

## Why

Phases 0–4 completed D&D Beyond sign-in, character import and merging, outbound sheet sync, campaign linking, and outbound Game Log roll posting. Rolls and live sheet updates made on D&D Beyond (web or mobile companion) still do not appear automatically in RPG Atelier. Phase 5 completes the integration roadmap (`DEC-014`) with live inbound Game Log events and echo-suppressed inbound sheet sync, eliminating browser tabs, browser extensions, manual refreshes, and feedback loops during play.

## What Changes

- Lock `tokio-tungstenite` (`0.28`, `rustls-tls-webpki-roots`) and `futures-util` (`0.3`, `sink`) behind the optional `ddb-auth` feature in `atelier-net`, and promote `tokio-tungstenite` from `proposed` to `decided` in `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md` (`crate_status: decided`).
- Extend `crates/atelier-core/src/importers/ddb_gamelog.rs` with tolerant inbound `DdbRollType`, `DdbRollKind`, and `DdbDiceOperation` deserialization, `InboundGameLogEvent` parsing (`dice/roll/fulfilled` and `character-sheet/character-update/fulfilled`, ignoring `source == "rpg-atelier"`, `dice/roll/pending`, empty roll arrays, and unknown event types), human-readable `(DDB)` roll log formatting, and a bounded `EventIdDeduplicator` (512-entry LRU/FIFO set).
- Extend `crates/atelier-core/src/importers/dndbeyond.rs` with exhaustion parsing (`conditions` entry `id == 4`, level `0..=6`) and `apply_ddb_inbound_live_sync`, merging live D&D Beyond play state (HP, max HP, temp HP, death saves, spell slots, pact slots, limited-use counters matched by `external_ref` / stable DDB ID, currency, inspiration / heroic inspiration, and exhaustion) while preserving custom non-DDB actions and items, local notes, and non-play fields.
- Extend `crates/atelier-net/src/protocol.rs` and `crates/atelier-net/src/session.rs` with `ClientRequest::SubmitExternalRoll` and `NetEvent::RemoteSubmitExternalRoll` featuring host-side input validation and actor ownership enforcement (`is_actor_owner` when `actor_id` is present).
- Add `crates/atelier-net/src/ddb_inbound.rs` (`#[cfg(feature = "ddb-auth")]`) with `DdbInboundWorker` managing the D&D Beyond Game Log WebSocket (`wss://game-log-api-live.dndbeyond.com/v1?gameId=...&userId=...&stt=...`) using an explicit `rustls` crypto provider, strict secret redaction, single `401` bearer token refresh, exponential reconnect backoff, and automatic 15–30 s adaptive polling fallback via `character-service/v5` `GET` for owned `sync_inbound` characters when the WebSocket is unavailable or the campaign is unlinked.
- Wire `DdbInboundWorker`, host-side `EventIdDeduplicator`, `record_inbound_snapshot` echo suppression, a `Sync from D&D Beyond` (`sync_inbound`) checkbox, manual `Sync now` inbound pull, and live transport status pills (`WS live`, `Polling`, `Offline`, `Re-auth needed`) into `crates/atelier-app/src/main.rs`.

## Capabilities

### New Capabilities
<!-- None; this change extends existing lobby and D&D Beyond importer capabilities. -->

### Modified Capabilities
- `p2p-lobby`: Accept and validate `ClientRequest::SubmitExternalRoll` from connected peers under GM authority and deduplicate external rolls by bounded `event_id` before appending and broadcasting `ServerBroadcast::LogAppended`.
- `dndbeyond-importer`: Parse, filter, format, and deduplicate inbound Game Log events; receive live events over WebSocket with adaptive `character-service/v5` polling fallback and secret redaction; and apply opt-in inbound live sheet sync with echo suppression and local-data preservation.

## Impact

- **Dependencies**: Adds optional `tokio-tungstenite` (`0.28`) and `futures-util` (`0.3`) behind `atelier-net/ddb-auth`; `--no-default-features` remains unaffected.
- **Crates & Files**: `Cargo.toml`, `crates/atelier-net/Cargo.toml`, `crates/atelier-core/src/importers/ddb_gamelog.rs`, `crates/atelier-core/src/importers/dndbeyond.rs`, `crates/atelier-net/src/protocol.rs`, `crates/atelier-net/src/session.rs`, `crates/atelier-net/src/ddb_inbound.rs` (new), `crates/atelier-net/src/lib.rs`, `crates/atelier-app/src/main.rs`.
- **Vault**: Updates `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md` (`tokio-tungstenite` promoted to `decided`, `crate_status: decided`) and `vault/00-Home.md`.
- **Out of Scope**: D&D Beyond character-list picker modal (tracked separately in GitHub issue #83), automatic structural level-up overwrites (manual "Update from D&D Beyond" merge remains separate), and non-exhaustion sheet condition arrays (no `"dnd5e"` sheet UI field exists yet).
