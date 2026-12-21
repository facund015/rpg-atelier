# Design

## Context

See `proposal.md` for motivation and scope. Current codebase baselines verified before drafting:

- **Campaign storage** ([campaign.rs](../../../crates/atelier-core/src/campaign.rs)): `SCHEMA_VERSION = 13`. `CampaignMetadata` holds `{ id, name, created_at, system_id }`. Migrations run sequentially in `CampaignStore::open`.
- **Dice engine** ([dice.rs](../../../crates/atelier-core/src/dice.rs)): `parse_expression` returns `DiceExpression { raw, root: ExprNode, pool }`. `evaluate` / `evaluate_with_rng` returns `RollOutcome { expression, rolls: Vec<DieRoll>, extra_rolls, modifier, total, .. }`. `ExprNode::is_additive_dice_compatible` already exists.
- **Networking** ([protocol.rs](../../../crates/atelier-net/src/protocol.rs), [session.rs](../../../crates/atelier-net/src/session.rs)): Remote player roll requests (`RollDice`, `RollActorCheck`, `ExecuteActorAction`, `RollActorInitiative`) are evaluated authoritatively by the GM host, which previously emitted only string-formatted `ServerBroadcast::LogAppended`. Targeted peer delivery already exists for `ServerBroadcast::Notification { target_peer_id, .. }`.
- **D&D Beyond auth and REST** ([ddb_auth.rs](../../../crates/atelier-net/src/ddb_auth.rs), [dndbeyond.rs](../../../crates/atelier-net/src/dndbeyond.rs), [ddb_sync.rs](../../../crates/atelier-net/src/ddb_sync.rs)): `DdbAuthManager` caches in-memory bearer JWTs with `DdbUserIdentity.user_id` parsed from `nameidentifier`. `fetch_active_campaigns`, `build_ddb_http_client`, `send_bearer_json_with_retry`, and `map_auth_err_to_write` are already implemented behind `#[cfg(feature = "ddb-auth")]`.
- **Phase 0 verified wire contract**: `POST https://game-log-rest-live.dndbeyond.com/v1/postMessage` accepted `source: "rpg-atelier"` with `Authorization: Bearer <token>` and `Content-Type: application/json`, returning HTTP `200` with an empty body for both `messageScope: "gameId"` and `messageScope: "userId"`.

## Goals / Non-Goals

**Goals:**
- Keep zero new crate dependencies by generating RFC 4122 UUIDv4 strings with `rand::RngCore` already in `atelier-core`.
- Keep all peers on strictly their own D&D Beyond credential per `DEC-014` (never transmit credentials or D&D Beyond user IDs over P2P).
- Guarantee exact consistency between RPG Atelier roll results and D&D Beyond Game Log payloads (no double rolling; `result.total == outcome.total` and `term.count == term.dice.len()` always hold).
- Keep `--no-default-features` compiling cleanly with zero warnings, and keep SQLite files portable across feature configurations.

**Non-Goals:**
- Inbound WebSocket / polling / `SubmitExternalRoll` (deferred to Phase 5).
- Exponential retry queues for ephemeral Game Log roll posts (one `401` token refresh retry is sufficient; network/429/5xx failures surface non-fatally).
- Posting bulk GM "Roll All" scene initiative (`enroll_scene_tokens_in_initiative`).

## Decisions

### 1. Unconditional Campaign Schema v14 (`campaign.rs`)
- Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub ddb_campaign_id: Option<u64>` directly on `CampaignMetadata` without feature gating, so SQLite files and wire snapshots stay compatible between default and `--no-default-features` builds.
- Bump `SCHEMA_VERSION` from `13` to `14`. Add `ddb_campaign_id INTEGER` to `CREATE TABLE IF NOT EXISTS campaigns` and add `migrate_v13_to_v14` (`ALTER TABLE campaigns ADD COLUMN ddb_campaign_id INTEGER; DELETE FROM schema_meta; INSERT INTO schema_meta (version) VALUES (14);`).
- Add `CampaignStore::set_ddb_campaign_id(&self, ddb_campaign_id: Option<u64>) -> Result<CampaignMetadata, StorageError>`, validating `id > 0 && id <= i64::MAX as u64` before persisting.
- **Alternative considered**: Feature-gating `ddb_campaign_id`. Rejected because disabling `ddb-auth` would break opening existing v14 databases or silently drop the link.

### 2. Clean-Room Two-Path Dice Serializer (`crates/atelier-core/src/importers/ddb_gamelog.rs`)
- Define clean-room wire structs matching the Phase 0 verified contract: `GameLogEvent`, `DdbRollRequest`, `DdbRollContext`, `DdbRollEntry`, `DdbDiceNotation`, `DdbDieTerm`, `DdbRollResult`, `DdbDie`, `DdbRollType`, `DdbRollKind`, and `DdbDiceOperation` (`Sum = 0`, `Min = 1`, `Max = 2`).
- Keep `source` fixed to `DDB_EVENT_SOURCE = "rpg-atelier"` and `setId` default to `"00102"`.
- Serialize `Option` wire fields (`entityId`, `entityType`, `connectionId`, `operand`, `avatarUrl`) as explicit JSON `null` (omit `skip_serializing_if`) to match the Phase 0 live-verified payload shape.
- **Two-path conversion from `RollOutcome`**:
  - **Path A (deterministic fixed-count AST traversal)**: Used when `parse_expression(&outcome.expression)` succeeds with `pool.is_none()`, `root.is_additive_dice_compatible()`, `outcome.extra_rolls.is_empty()`, and no variable-count modifiers (`RerollOnce`, `RerollRecursive`, `ExplodeOnce`, `ExplodeRecursive`). Traverse `ExprNode` left-to-right matching `eval_ast_node` order with a slice cursor over `outcome.rolls` (falling back to Path B if cursor end != `outcome.rolls.len()`).
    - For a positive supported-size die (`4, 6, 8, 10, 12, 20, 100`) with a single `KeepHighest(k)` modifier, emit all rolled non-excluded dice of that term with `operation = Max (2)`, `operand = Some(k)`, and `count = dice.len()`.
    - For a single `KeepLowest(k)` modifier, emit all rolled non-excluded dice with `operation = Min (1)`, `operand = Some(k)`, and `count = dice.len()`.
    - Otherwise, emit kept non-excluded dice with `operation = Sum (0)`, `operand = None`, and `count = dice.len()` (fixing the mismatch where a filtered term reports the pre-filter die count).
    - Fold negative-sign dice terms, unsupported die sizes, and numeric literals into `constant`.
  - **Path B (variable-count / reroll / explode / pool / multiplicative fallback)**:
    - For additive expressions with empty `extra_rolls`, group consecutive kept positive supported-size dice by `sides` into `Sum (0)` terms (`count = group.len()`) and set `constant = outcome.total - sum(emitted_values)`.
    - For multiplicative/divisive expressions or non-empty `extra_rolls`, emit `set: []` and `constant = outcome.total`.
- **Invariants**: `emitted_contribution + constant == outcome.total` and `term.count as usize == term.dice.len()` hold for every output.
- **RollKind inference**: Set `CriticalHit` when caller marks a critical hit (damage rolls); otherwise infer `Advantage` for leading `2d20kh1`/`3d20kh1` and `Disadvantage` for leading `2d20kl1`.
- **Alternative considered**: Modifying `atelier-core::dice::RollOutcome` directly to retain AST spans. Rejected as larger blast radius when Path A already mirrors `eval_ast_node` deterministically.

### 3. Host-Authoritative Remote Roll Delivery (`protocol.rs` and `session.rs`)
- Add two `ServerBroadcast` variants:
  - `CampaignMetadataUpdated { metadata: CampaignMetadata }` — updates `self.snapshot.metadata` on host relay and broadcasts to all peers.
  - `RollFulfilled { target_peer_id: String, actor_id: Option<i64>, request: DdbRollRequest }` — routed in `session.rs` exclusively to `target_peer_id` (mirroring `ServerBroadcast::Notification` lookup).
- Host emits `RollFulfilled` for a remote player roll only when `system_id == "dnd5e"` and `metadata.ddb_campaign_id.is_some()`.
- Upon receiving `RollFulfilled`, the rolling player resolves its own local vault `DndBeyondSource` (strictly matched to `profile_id` and `local_peer_id`), stamps `gameId`, `entityId`/`entityType`/`avatarUrl`, and `messageScope = "gameId"`, and enqueues the request on its own `DdbGameLogDispatcher`. The dispatcher stamps `userId` from the JWT `nameidentifier` claim immediately before sending.
- **Alternative considered**: Sending a player's DDB credential to the GM host. Explicitly rejected by `DEC-014`.
- **Alternative considered**: Having the remote client re-roll locally for DDB. Rejected because RPG Atelier and DDB Game Log would show divergent die faces and totals.

### 4. Capture Roll Outcomes in Combat Action and Initiative Paths (`main.rs`)
- Add `evaluate_formula_outcome(formula: &str) -> (i64, Option<RollOutcome>)` alongside `evaluate_formula_amount` so save damage, attack damage/crit, and direct damage/healing preserve exact rolled dice.
- Update `roll_actor_initiative_values` to return `(i32, i32, String, Option<RollOutcome>)`.
- Hidden-token scoping helper: for a GM roll on `actor_id`, use `messageScope = "userId"` if the active scene contains at least one token linked to `actor_id` and every such token has `visible_to_players == false`; otherwise use `"gameId"`.
- Keep `entityId`/`entityType = "character"`/`avatarUrl` attached strictly when the rolling peer owns a vault character linked to that `actor_id` with `DndBeyondSource`.
- `RollActorCheck` posts both regular checks and pending saves; `ExecuteActorAction` bundles attack to-hit and damage/crit rolls for an attack (or emits save damage / direct damage / healing rolls) into one `DdbRollRequest` per resolved roll/target so the DDB Game Log stays readable.

### 5. Outbound Game Log Client & Dispatcher (`crates/atelier-net/src/ddb_gamelog.rs`)
- Gate behind `#[cfg(feature = "ddb-auth")]` alongside `ddb_auth.rs` and `ddb_sync.rs`.
- Make `build_ddb_http_client`, `send_bearer_json_with_retry`, and `map_auth_err_to_write` `pub(crate)` in `dndbeyond.rs` to avoid duplicating bearer/401/redaction plumbing.
- Expose `post_gamelog_event` (and `pub(crate) post_gamelog_event_at` for mock HTTP tests), stamping `userId` from `DdbAuthToken.identity.user_id` via `DdbAuthManager::bearer_token` (and refreshing once on `401`). If `user_id` is absent, fail gracefully with a clear non-fatal error without sending an invalid event.
- Provide `DdbGameLogDispatcher` backed by a bounded `tokio::sync::mpsc::channel(64)` (`try_send` so UI never blocks even if offline or saturated) on a dedicated background runtime thread, reporting `DdbGameLogStatus` updates (`Idle`, `Sent`, `AuthRequired`, `Forbidden`, `Failed`) via an `std::sync::mpsc` channel and `repaint` callback.
- Add `spawn_fetch_active_campaigns` in `dndbeyond.rs` mirroring `spawn_authenticated_dndbeyond_fetch` so the GM campaign picker fetches asynchronously off the UI thread.

### 6. Campaign Link UI Placement (`main.rs`)
- **GM Play tab** (`render_play_tab_left_cards`): For `"dnd5e"` campaigns, add a compact **D&D Beyond Game Log** card displaying linked campaign ID/name + **Unlink**, or when unlinked:
  - Auto-prompt banner if any local vault or campaign-linked character carries `dndbeyond_source.campaign_id` (one-click **Link #\<id\>** plus **Dismiss**).
  - Active-campaigns picker button (**Load Campaigns**) when signed in, populating a selectable list of `DdbCampaignSummary` entries.
  - Manual campaign ID/URL text input + **Link** button using `normalize_dndbeyond_campaign_id`.
- **GM Characters tab**: When `"dnd5e"` and unlinked and a detected `campaign_id` is not dismissed, render a compact one-line auto-prompt banner with **Link #\<id\>** and **Dismiss**.
- **D&D Beyond Account modal**: Show read-only linked D&D Beyond campaign status (`Linked to campaign #<id>` or `No campaign linked`) when a `"dnd5e"` campaign is open so both GM and remote players can confirm Game Log status in one place.

## Risks / Trade-offs

- **Undocumented Game Log endpoint / rate limits** → Non-blocking bounded channel, non-fatal error reporting, and omitting bulk "Roll All" initiative posts avoid blocking play or triggering bursts.
- **Hidden-token information leak** → GM rolls for hidden-token actors default to `messageScope = "userId"` (self-only).
- **Empty `200` HTTP response** → `send_bearer_json_with_retry` already returns `Ok(Value::Null)` on empty success bodies.
- **Keychain access during tests** → `AtelierApp::default()` already uses `MemoryCredentialStore`, and `DdbGameLogDispatcher` accepts any `Arc<DdbAuthManager>` without touching the OS keychain in tests.
- **Stale cross-compile / feature-off builds** → All `ddb-gamelog` HTTP/dispatcher code stays behind `#[cfg(feature = "ddb-auth")]`; `CampaignMetadata.ddb_campaign_id`, `normalize_dndbeyond_campaign_id`, and `importers::ddb_gamelog` remain unconditional pure Rust.

## Migration Plan

1. Opening any v1–v13 SQLite campaign automatically runs `migrate_v13_to_v14`, appending nullable `ddb_campaign_id INTEGER` and setting `schema_meta.version = 14`.
2. Existing campaigns start unlinked (`ddb_campaign_id = None`) with zero behavior change until the GM explicitly links a campaign.
3. Unlinking resets `ddb_campaign_id` to `NULL` and stops outbound Game Log posting immediately.
