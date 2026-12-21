# Design

## Context

Phases 0–4 are merged on `main` (see `proposal.md` for motivation). Key verified building blocks already exist:
- `crates/atelier-core/src/importers/ddb_gamelog.rs` serializes outbound `GameLogEvent` / `DdbRollRequest` payloads with `source = "rpg-atelier"`.
- `crates/atelier-core/src/importers/dndbeyond.rs` parses v5 character payloads (`hp`, `max_hp`, `temp_hp`, `death_save_successes`, `death_save_failures`, spell/pact slots, `currencies`, `inspiration`/`heroic_inspiration`, and `SheetAction.external_ref`) and implements `merge_dndbeyond_update`.
- `crates/atelier-net/src/ddb_sync.rs` already implements `DdbOutboundSyncWorker::record_inbound_snapshot(snapshot)` to clear dirty flags and reset the baseline/desired snapshot without scheduling outbound `PUT`s.
- `crates/atelier-net/src/dndbeyond.rs` provides `fetch_dndbeyond_character_with_auth` with single `401` retry and secret redaction.
- `crates/atelier-app/src/main.rs` provides `render_ddb_sync_bar`, `render_ddb_campaign_link_card`, `save_and_broadcast_actor_update`, `append_combat_log`, and `NetEvent::RemoteUpdateActorSheet`.
- Phase 0 verified `wss://game-log-api-live.dndbeyond.com/v1?gameId={gameId}&userId={userId}&stt={bearer_jwt}` returns HTTP `101` with `tokio-tungstenite 0.28` + `rustls-tls-webpki-roots`.

## Goals / Non-Goals

**Goals:**
- Deliver live inbound `dice/roll/fulfilled` and `character-sheet/character-update/fulfilled` events from D&D Beyond over WebSocket with automatic reconnect and 15–30 s adaptive polling fallback.
- Guarantee zero outbound echo `PUT` loops, zero self-echo roll loops (`source == "rpg-atelier"`), and zero duplicate campaign log entries across multi-peer sessions.
- Keep all credentials strictly in memory / OS keychain, redact `stt` JWT query parameters from every error path, and compile cleanly with `--no-default-features`.

**Non-Goals:**
- Character-list picker modal (tracked in GitHub issue #83).
- Auto-applying structural level-ups, feats, or equipment additions during live play (manual "Update from D&D Beyond" merge handles those).
- Full non-exhaustion condition arrays on `"dnd5e"` sheets (currently `"dnd5e"` tracks `exhaustion`, `concentrating`, and `surprised`).

## Decisions

### 1. Optional WebSocket dependencies and explicit `rustls` crypto provider
- **Choice**: Add `tokio-tungstenite = { version = "0.28", features = ["rustls-tls-webpki-roots"] }` and `futures-util = { version = "0.3", default-features = false, features = ["sink"] }` to `Cargo.toml`, wired as optional dependencies under `atelier-net`'s `ddb-auth` feature. Promote `tokio-tungstenite` to `decided` in `DEC-014` (`crate_status: decided`).
- **TLS Safety**: `Cargo.lock` contains both `ring` and `aws-lc-rs`. `rustls 0.23` panics on connect if two crypto providers are compiled in without an explicit provider. `ddb_inbound.rs` installs or builds an explicit `tokio_tungstenite::Connector::Rustls` using `rustls::crypto::ring::default_provider()` (or a `Once`-guarded default provider install) so TLS handshakes never panic under any feature combination.
- **Alternative considered**: Default `tokio-tungstenite` implicit provider discovery — rejected due to multi-provider panic risk.

### 2. Strict secret redaction on WebSocket URLs and errors
- **Choice**: Never log, print, or store the full `wss://game-log-api-live.dndbeyond.com/v1?gameId=...&userId=...&stt=<jwt>` URL. Construct it only inside the connect attempt, and pass every error string returned by `tokio-tungstenite` or HTTP polling through `redact_secrets(..., &[token.jwt.as_str()])` before emitting status or error events.
- **Alternative considered**: Custom error enum stripping error bodies — rejected as losing useful network diagnostics when redaction preserves non-secret context cleanly.

### 3. Tolerant inbound deserialization and `(DDB)` roll formatter
- **Choice**: Keep outbound `Serialize` implementations on `DdbRollType`, `DdbRollKind`, and `DdbDiceOperation` unchanged. Implement tolerant `Deserialize` on `DdbRollType` so standard labels deserialize as before, `"healing"` maps to `Heal`, and unknown/damage-type strings (such as `"fire"` or `"slashing"`) map to `Damage` rather than failing the frame. Add `InboundGameLogEvent` in `crates/atelier-core/src/importers/ddb_gamelog.rs`:
  - `dice/roll/fulfilled`: ignore if `source == DDB_EVENT_SOURCE` (`"rpg-atelier"`) or if `rolls` is empty; extract `id`, `user_id`, `source`, optional `entity_id`, and `DdbRollRequest`.
  - `character-sheet/character-update/fulfilled`: extract `character_id` from `data.characterId` (or fallback `entityId` parsed as `u64`).
  - `dice/roll/pending` and any unknown `eventType`: return `Ok(None)` cleanly.
- Format inbound rolls via a clean-room formatter returning `(actor_name, summary)` with `(DDB)` attribution so entries render cleanly in the existing campaign log panel (including fallback when `parse_roll_log_content` does not recognize a custom multi-roll layout).
- Provide `EventIdDeduplicator` backed by a bounded `VecDeque<String>` + `HashSet<String>` (default capacity `512`) giving O(1) lookup and deterministic FIFO eviction.

### 4. Multi-peer deduplication and host authority (`ClientRequest::SubmitExternalRoll`)
- **Choice**: Add `ClientRequest::SubmitExternalRoll { event_id, actor_id, actor_name, summary, source }` (and matching `NetEvent::RemoteSubmitExternalRoll`).
  - Bounded validation in `session.rs`: reject blank or oversized fields (e.g., `event_id` 1..=128 bytes, `actor_name` 1..=128 bytes, `summary` 1..=1024 bytes, `source` 1..=64 bytes).
  - Ownership validation in `session.rs`: if `actor_id` is `Some(aid)`, require `is_actor_owner(aid, &peer_id)` or reject with `ServerBroadcast::Rejected`.
  - Remote player filtering in `main.rs`: when a remote player receives `ExternalRollReceived`, submit `SubmitExternalRoll` only for rolls tied to an actor they strictly own or freeform rolls matching their own D&D Beyond `user_id` (when known).
  - Host deduplication in `main.rs`: the GM feeds both GM-observed WebSocket rolls and `NetEvent::RemoteSubmitExternalRoll` through a single host-side `EventIdDeduplicator` (capacity 512) before calling `append_combat_log` (which persists to SQLite and broadcasts `ServerBroadcast::LogAppended`).
- **Why**: Multiple peers in the same linked D&D Beyond campaign each open their own WebSocket and hear the same campaign roll. Converging into one host-side bounded deduplicator prevents duplicate log lines while preserving strict ownership and keeping third-party user IDs off the wire.

### 5. Exhaustion parsing and `apply_ddb_inbound_live_sync`
- **Choice**: In `crates/atelier-core/src/importers/dndbeyond.rs`:
  - Extract exhaustion level (`0..=6`) from D&D Beyond v5 `data.conditions` entries where `id == 4` (reading `level`, defaulting to `0` when absent).
  - Add `apply_ddb_inbound_live_sync(existing_sheet_json: &str, incoming_bytes: &[u8], character_id: u64) -> Result<(String, bool), DndBeyondImportError>` returning the updated sheet JSON and whether any tracked field changed.
  - Updated live fields only: `hp`, `max_hp`, `temp_hp`, `death_save_successes`, `death_save_failures`, `spell_slot_1..=9_{used,max}`, `pact_slot_{level,used,max}`, limited-use `uses_remaining`/`uses_max` on `sheet_attacks`, `sheet_spells`, and `sheet_features` matched by `external_ref` (or unambiguous normalized name/category fallback), `currency`, `inspiration` / `heroic_inspiration` (matching sheet edition), and `exhaustion`.
  - Preserved fields: custom non-DDB actions and items, local notes (`feats_notes`, `general_feats`), ability scores, classes, proficiencies, defenses, edition, and campaign links.
  - **Echo suppression ordering**: Before calling `save_and_broadcast_actor_update` (GM) or sending `ClientRequest::UpdateActorSheet` (remote player), construct `DdbSyncSnapshot::from_sheet_json(character_id, &updated_sheet_json)` and call `worker.record_inbound_snapshot(snapshot)`. If `changed == false`, skip both the write and broadcast.

### 6. `DdbInboundWorker` state machine (`crates/atelier-net/src/ddb_inbound.rs`)
- **Inputs/Commands**: `Configure { profile_id, game_id: Option<u64>, tracked_chars: Vec<u64> }`, `PullNow { character_id: u64 }`, `Shutdown`.
- **Events**: `StatusChanged(DdbInboundStatus)` (`Offline`, `WsLive`, `Polling`, `ReauthNeeded { detail }`), `ExternalRollReceived(InboundExternalRoll)`, `CharacterUpdated { character_id: u64, raw_bytes: Vec<u8> }`.
- **WS & Fallback Behavior**:
  - When `game_id` is `Some(gid)` and a session exists, fetch bearer JWT via `DdbAuthManager::bearer_token`, connect to `wss://game-log-api-live.dndbeyond.com/v1?gameId={gid}&userId={uid}&stt={jwt}` (plain `ws://` supported for local loopback unit tests via `spawn_with_endpoints`).
  - On HTTP `401` upgrade failure, call `force_refresh` and retry once; if still `401`, emit `ReauthNeeded` and pause WS until reconfigured/re-authenticated.
  - On transient WS failure or disconnect, apply exponential backoff (`1s` -> `2s` -> `4s` -> `8s` -> `15s` cap). After 2 consecutive failures, transition to `Polling` while probing WS reconnect periodically on the backoff schedule.
  - When `game_id` is `None` and `tracked_chars` is non-empty, operate directly in `Polling` mode.
  - Adaptive polling interval: `20s` (within the 15–30 s target), fetching each owned `sync_inbound` character via `character-service/v5` `GET`. Hash raw response bytes with BLAKE3 (already in `atelier-net`) and emit `CharacterUpdated` only when the hash differs from the last seen hash (or on explicit `PullNow`).
- **UI Placement**:
  - `render_ddb_sync_bar`: add `Sync from D&D Beyond` checkbox (`sync_inbound`), show inbound transport pill (`WS live`, `Polling`, `Offline`, `Re-auth needed`) beside the outbound sync pill, and make `Sync now` trigger both outbound flush (if `sync_outbound`) and `PullNow` (if `sync_inbound`).
  - `render_ddb_campaign_link_card` (GM Play tab): show live inbound transport status pill alongside existing Game Log outbound status.

## Risks / Trade-offs
- **Multi-provider `rustls` panic** → Mitigate by explicitly supplying a `ring`-backed `rustls::ClientConfig` connector (with `Once` provider install) and verifying with mock WS tests.
- **Token leakage via `stt` query string** → Mitigate by never logging WS URLs and passing every error string through `redact_secrets` before emitting.
- **Inbound-to-outbound `PUT` echo loop** → Mitigate by calling `record_inbound_snapshot` synchronously before local state mutation and asserting `0` outbound `PUT`s in a headless mock-server test.
- **Duplicate log entries in multi-peer sessions** → Mitigate with a single GM-side 512-entry `EventIdDeduplicator` covering both GM WS frames and `SubmitExternalRoll` requests.
- **Polling overhead / rate limits** → Mitigate with a 20 s interval, tracking only owned `sync_inbound` characters, and BLAKE3 response-hash skipping.
