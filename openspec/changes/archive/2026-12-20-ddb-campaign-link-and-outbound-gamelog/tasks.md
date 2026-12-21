# Tasks

## 1. Campaign Storage v14 & Campaign URL Normalization

- [x] 1.1 Bump `SCHEMA_VERSION` to `14` in `crates/atelier-core/src/campaign.rs`, add nullable `ddb_campaign_id INTEGER` to `campaigns`, add `#[serde(default, skip_serializing_if = "Option::is_none")] pub ddb_campaign_id: Option<u64>` to `CampaignMetadata`, implement `migrate_v13_to_v14` and `CampaignStore::set_ddb_campaign_id` (validating positive `i64`-representable IDs), update existing `CampaignMetadata` test literals across workspace crates, and verify `cargo test -p atelier-core campaign::tests` passes with new v14 migration and link/unlink persistence tests.
- [x] 1.2 Add `normalize_dndbeyond_campaign_id` to `crates/atelier-core/src/importers/dndbeyond.rs` accepting positive numeric IDs and trusted HTTPS or schemeless `dndbeyond.com`/`ddb.ac` campaign URLs (`/campaigns/<id>`, `/campaigns/join/<id>`) while rejecting zero, non-numeric IDs, userinfo, custom ports, and untrusted hosts, and verify unit tests pass via `cargo test -p atelier-core importers::dndbeyond::tests`.

## 2. Clean-Room Game Log & Dice Notation Serializer

- [x] 2.1 Create `crates/atelier-core/src/importers/ddb_gamelog.rs` (exported from `crates/atelier-core/src/importers/mod.rs`) with clean-room wire structs (`GameLogEvent`, `DdbRollRequest`, `DdbRollContext`, `DdbRollEntry`, `DdbDiceNotation`, `DdbDieTerm`, `DdbRollResult`, `DdbDie`, `DdbRollType`, `DdbRollKind`, `DdbDiceOperation`), `DDB_EVENT_SOURCE = "rpg-atelier"`, explicit JSON `null` serialization for optional wire fields, and RFC 4122 UUIDv4 generation via `rand::RngCore`. Verify module compiles cleanly with `cargo check -p atelier-core`.
- [x] 2.2 Implement the two-path `RollOutcome` serializer (Path A deterministic fixed-count AST walk with single `kh`/`kl` mapped to `MAX`/`MIN`, Path B fallback grouping consecutive kept positive supported-size dice for reroll/explode/pool and folding non-representable terms into `constant`) plus `RollKind` inference (`advantage`, `disadvantage`, `critical hit`, `""`). Add unit tests covering standard `1d20+5`, `2d20kh1+5`, `2d20kl1+3`, critical damage, `4d6kh3`, `4d6dl1`, `2d6ro1`, multi-term, subtracted dice (`1d20-1d4`), unsupported `2d3+1`, multiplicative `(1d6+2)*2`, pure constants, `source == "rpg-atelier"`, and JSON wire shape; verify `cargo test -p atelier-core importers::ddb_gamelog::tests` passes.

## 3. Protocol & P2P Session Routing

- [x] 3.1 Add `ServerBroadcast::CampaignMetadataUpdated { metadata: CampaignMetadata }` and `ServerBroadcast::RollFulfilled { target_peer_id: String, actor_id: Option<i64>, request: DdbRollRequest }` to `crates/atelier-net/src/protocol.rs`, update `crates/atelier-net/src/session.rs` to update snapshot metadata and broadcast `CampaignMetadataUpdated` to all peers while routing `RollFulfilled` exclusively to `target_peer_id`, and verify protocol/session tests pass via `cargo test -p atelier-net -- --test-threads=1` including new tests for live metadata sync and peer-isolated `RollFulfilled` delivery.

## 4. Outbound Game Log HTTP Client, Dispatcher & Active-Campaigns Fetch Task

- [x] 4.1 In `crates/atelier-net/src/dndbeyond.rs` (under `#[cfg(feature = "ddb-auth")]`), expose `pub(crate)` `build_ddb_http_client`, `send_bearer_json_with_retry`, and `map_auth_err_to_write`, add asynchronous `spawn_fetch_active_campaigns` mirroring `spawn_authenticated_dndbeyond_fetch`, and verify `cargo check -p atelier-net` and `cargo check -p atelier-net --no-default-features` pass.
- [x] 4.2 Create `crates/atelier-net/src/ddb_gamelog.rs` (gated on `#[cfg(feature = "ddb-auth")]` and exported in `crates/atelier-net/src/lib.rs`) with `DDB_GAMELOG_POST_URL`, `post_gamelog_event` (and `pub(crate) post_gamelog_event_at`), `DdbGameLogDispatcher` (bounded `channel(64)` using `try_send` on a background runtime thread with `repaint` callback), and `DdbGameLogStatus`. Stamp `userId` from JWT `nameidentifier` and retry once on HTTP `401`. Add mock HTTP server tests for `200` empty body, `userId` stamping, single `401` refresh retry, `403`/network non-fatal errors, and secret redaction; verify `cargo test -p atelier-net ddb_gamelog::tests -- --test-threads=1` passes.

## 5. GM Campaign Link UI & Outbound Roll Wiring

- [x] 5.1 Add GM campaign linking/unlinking handlers (persisting via `set_ddb_campaign_id` and broadcasting `ServerBroadcast::CampaignMetadataUpdated`), asynchronous `active-campaigns` loading state, and UI in `crates/atelier-app/src/main.rs`: Play tab **D&D Beyond Game Log** card for `"dnd5e"` campaigns (linked status + Unlink, active-campaigns picker when signed in, manual ID/URL fallback, dismissible auto-prompt banner from `dndbeyond_source.campaign_id`), compact auto-prompt banner in GM Characters tab, and read-only campaign link status inside `render_ddb_account_modal`. Verify with headless UI tests covering link/unlink, URL validation errors, and auto-prompt dismissal via `cargo test -p atelier-app ddb`.
- [x] 5.2 Add `evaluate_formula_outcome(formula: &str) -> (i64, Option<RollOutcome>)`, extend `roll_actor_initiative_values` to return `Option<RollOutcome>`, add hidden-token `messageScope` helper (`"userId"` when active-scene tokens linked to the actor are all hidden from players), and wire outbound `dice/roll/fulfilled` posting (local GM enqueue and host-to-peer `ServerBroadcast::RollFulfilled` handling) across `RollDice`, `RollActorCheck` (including pending saves), `ExecuteActorAction`, and single-actor `RollActorInitiative` while keeping `enroll_scene_tokens_in_initiative` excluded. Add headless app tests verifying local GM hidden/public scoping, remote player `RollFulfilled` enqueueing with strict owner entity metadata, and non-fatal unlinked/signed-out behavior; verify `cargo test -p atelier-app` passes.

## 6. Full Verification & Hygiene Check

- [x] 6.1 Run `cargo check --workspace --no-default-features`, `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, and `cargo build --workspace`, confirming zero warnings and all tests green.
- [x] 6.2 Inspect `git diff` to confirm zero TTRPG rules prose, no copyrighted setting/spell/monster names, no `source: "avrae"` spoofing, and no real credentials, cookies, JWTs, or personal D&D Beyond IDs in code, tests, or OpenSpec files.

## Workflow follow-up

- Wait for user review and `/openspec-apply-change` before editing Rust source code.
- Archive the change with `/openspec-archive-change`, commit, push, and open a PR onto `main` after implementation and verification complete.
