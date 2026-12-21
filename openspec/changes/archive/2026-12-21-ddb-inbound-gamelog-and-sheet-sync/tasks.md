# Tasks

## 1. Dependencies and Vault Decision Update

- [x] 1.1 Add `tokio-tungstenite = { version = "0.28", features = ["rustls-tls-webpki-roots"] }` and `futures-util = { version = "0.3", default-features = false, features = ["sink"] }` to `Cargo.toml`, wire both as optional dependencies under `ddb-auth` in `crates/atelier-net/Cargo.toml`, and verify `cargo check -p atelier-net --no-default-features` succeeds without compiling them.
- [x] 1.2 Promote `tokio-tungstenite` from `proposed` to `decided` (`crate_status: decided`) in `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md` and update `vault/00-Home.md` to reflect Phase 5, verifying valid YAML frontmatter and wikilinks.

## 2. Inbound Game Log Parser, Formatter, and Deduplicator

- [x] 2.1 Add tolerant inbound `Deserialize` handling on `DdbRollType` (mapping `"healing"` to `Heal` and damage-type strings such as `"fire"` or `"slashing"` to `Damage`) while preserving existing outbound `Serialize` output, and verify with unit tests in `crates/atelier-core/src/importers/ddb_gamelog.rs`.
- [x] 2.2 Add `InboundGameLogEvent` parsing (`dice/roll/fulfilled` filtering `source == "rpg-atelier"` and empty roll lists, `character-sheet/character-update/fulfilled` reading `data.characterId` with `entityId` fallback, ignoring `dice/roll/pending` and unknown events), clean-room `(DDB)` roll log formatting, and bounded 512-entry `EventIdDeduplicator` in `crates/atelier-core/src/importers/ddb_gamelog.rs`, verifying echo filtering, multi-roll formatting, and FIFO eviction with unit tests.

## 3. Exhaustion Extraction and Inbound Live Sheet Sync

- [x] 3.1 Parse D&D Beyond exhaustion (`conditions` entry `id == 4`, level clamped `0..=6`) in `crates/atelier-core/src/importers/dndbeyond.rs` and verify with synthetic 2014 and 2024 JSON unit tests.
- [x] 3.2 Implement `apply_ddb_inbound_live_sync` in `crates/atelier-core/src/importers/dndbeyond.rs` updating HP, max HP, temp HP, death saves, spell slots, pact slots, `external_ref`/name-matched limited uses, currency, inspiration / heroic inspiration, and exhaustion while preserving custom non-DDB actions/items, local notes, and non-play fields, returning `(updated_sheet_json, changed)`. Verify change detection and preservation with unit tests.

## 4. P2P External Roll Submission and Authority

- [x] 4.1 Add `ClientRequest::SubmitExternalRoll` and `NetEvent::RemoteSubmitExternalRoll` in `crates/atelier-net/src/protocol.rs` and `crates/atelier-net/src/session.rs` with bounded field validation and `is_actor_owner` enforcement when `actor_id` is `Some`, rejecting invalid or unauthorized requests with `ServerBroadcast::Rejected`.
- [x] 4.2 Add loopback session tests in `crates/atelier-net/src/session.rs` verifying valid owned-actor/freeform submission, blank/oversized field rejection, and non-owner `actor_id` rejection; verify with `cargo test -p atelier-net -- --test-threads=1`.

## 5. Inbound WebSocket and Adaptive Polling Worker

- [x] 5.1 Implement `crates/atelier-net/src/ddb_inbound.rs` (`#[cfg(feature = "ddb-auth")]`) and export it from `crates/atelier-net/src/lib.rs` with `DdbInboundWorker`, explicit `ring`-backed `rustls` connector safety, secret redaction on every WebSocket/HTTP error (never logging `stt` URLs), single `401` bearer token refresh, exponential backoff (`1s`..`15s`), automatic `20s` polling fallback via `character-service/v5` `GET` with BLAKE3 change skipping, and `PullNow`.
- [x] 5.2 Add mock local WebSocket (`tokio-tungstenite::accept_async`) and mock HTTP polling tests in `crates/atelier-net/src/ddb_inbound.rs` verifying live roll and character-update delivery, `source == "rpg-atelier"` filtering, `401` refresh retry, `stt` token redaction, WS-to-polling fallback, and unchanged-payload skipping; verify with `cargo test -p atelier-net -- --test-threads=1`.

## 6. App Integration, Echo Suppression, and UI

- [x] 6.1 Wire `DdbInboundWorker` lifecycle, host-side `EventIdDeduplicator`, remote player `SubmitExternalRoll` forwarding (owned-actor or matching own `user_id`), and `CharacterUpdated` handling (calling `record_inbound_snapshot` before applying GM `save_and_broadcast_actor_update` or remote `ClientRequest::UpdateActorSheet`) in `crates/atelier-app/src/main.rs`.
- [x] 6.2 Add the `Sync from D&D Beyond` (`sync_inbound`) checkbox, inbound transport status pills (`WS live`, `Polling`, `Offline`, `Re-auth needed`), and inbound pull on `Sync now` in `render_ddb_sync_bar`, plus the live transport status pill in `render_ddb_campaign_link_card` in `crates/atelier-app/src/main.rs`.
- [x] 6.3 Add headless tests in `crates/atelier-app/src/main.rs` covering multi-peer `event_id` deduplication, echo-suppressed inbound sheet sync (asserting `0` outbound `PUT`s against a mock server), ownership isolation, and status pill rendering; verify with `cargo test -p atelier-app`.

## 7. Integration Verification

- [x] 7.1 Run `cargo check --workspace --no-default-features`, `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, and `cargo build --workspace`, confirming zero warnings and all tests passing.
- [x] 7.2 Inspect `git diff` to confirm zero secrets, zero personal D&D Beyond IDs, zero copyrighted rules/content text, and zero `source: "avrae"` strings.

## Workflow follow-up

- Archive the change with `/openspec-archive-change` after review and implementation complete.
- Commit, push `feat/ddb-phase5-inbound-gamelog-sheet-sync`, and open a pull request onto `main`.
