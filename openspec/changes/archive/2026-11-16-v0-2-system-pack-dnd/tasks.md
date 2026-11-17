# Tasks

## 1. System Pack Engine & Built-in D&D Pack (`atelier-core`)

- [x] 1.1 Add `rhai` to `Cargo.toml` and `crates/atelier-core/Cargo.toml`, create `crates/atelier-core/src/system_pack.rs` (export in `lib.rs`) defining `PackManifest`, `PackSection`, `PackField`, `RollMode` (`Normal`, `Advantage`, `Disadvantage`), `SystemPack` (`compile`, `default_sheet`, `evaluate_derived`, `build_roll_expression`, bounded `max_operations`), and built-in `"dnd5e"` manifest + Rhai script; verify with `cargo test -p atelier-core --offline` covering derived modifiers/proficiency, Normal/Advantage/Disadvantage roll generation, and runaway-script termination.

## 2. Schema v4 Actor Persistence & Token Linking (`atelier-core`)

- [x] 2.1 Upgrade `SCHEMA_VERSION = 4` in `crates/atelier-core/src/campaign.rs` (`campaigns.system_id`, `actors` table, `tokens.actor_id`, `ActorRecord`, CRUD methods `create_actor`, `update_actor`, `delete_actor`, `set_token_actor`, and v1/v2/v3->v4 migration); verify with `cargo test -p atelier-core --offline` covering v3 migration, actor CRUD, peer ownership persistence, and token-actor unlinking on delete.

## 3. Live P2P Actor Sync & Ownership Enforcement (`atelier-net`)

- [x] 3.1 Extend `ClientRequest` (`UpdateActorSheet`, `RollActorCheck`) and `ServerBroadcast` (`ActorUpserted`, `ActorDeleted`, `TokenUpdated`) plus `AtelierProtocol::accept` and `NetBridge` host/client handlers in `crates/atelier-net/src/protocol.rs` and `session.rs` so GM owns actor create/delete/assign/link and players can only mutate or roll actors where `owner_peer_id == Some(peer_id)`; verify with `cargo test -p atelier-net --offline` proving authorized player sync and unauthorized edit rejection.

## 4. Characters Drawer UI & Check Rolls (`atelier-app`)

- [x] 4.1 Add `[Play | Characters]` tab switching in `session_panel` (`crates/atelier-app/src/main.rs`), render schema-driven fields and Rhai-computed stats using uniform `theme` full-width cards, support GM actor create/delete/owner-assignment and token linking, and provide `Normal / Adv / Disadv` check roll buttons appending results to the session log; verify with `cargo test -p atelier-app --offline`, `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `npx --offline @fission-ai/openspec validate --strict "v0-2-system-pack-dnd"`.

## Workflow follow-up

- Sync specs, archive `v0-2-system-pack-dnd`, update `vault/00-Home.md`, commit, push, and open a PR onto `main`.
