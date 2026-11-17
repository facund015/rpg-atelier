# Design

## Context

RPG Atelier's SQLite schema is at v3 (`campaigns`, `scenes`, `tokens`, `assets`, `log_entries`) and persistent user profiles now give every player a stable cryptographic `PeerInfo.id`. `DEC-008` requires keeping core Rust structs strictly system-agnostic while delivering a scripted D&D starter pack first. See `proposal.md` for motivation.

## Goals / Non-Goals

**Goals:**
- Embed `rhai` cleanly in `atelier-core` with operation-count and recursion bounds (`set_max_operations`, `set_max_expr_depths`) so pack scripts evaluate safely across Windows 11, macOS ARM, and Linux without C build dependencies.
- Keep `CampaignMetadata.system_id`, `ActorRecord.sheet_json`, and `TokenRecord.actor_id` completely free of D&D-specific Rust fields.
- Upgrade SQLite cleanly (`SCHEMA_VERSION = 4`) while migrating v1/v2/v3 databases without data loss.
- Enforce server-side GM ownership checks on live actor mutations (`owner_peer_id == Some(authenticated_peer_id)`).

**Non-Goals:**
- Offline player character drafts & reconnect conflict resolution (`DEC-009` phase 2 — deferred to the follow-up change once live actor sync lands).
- Custom in-app pack file editor/installer UI (v0.2 ships built-in `"dnd5e"` pack manifest + Rhai script; filesystem pack loading can layer onto the same loader cleanly).
- Full D&D spell slots, inventory, conditions, or compendium browser (deferred beyond starter sheet & checks).

## Decisions

1. **Pure-Rust `rhai` scripting engine (`atelier-core::system_pack`)**
   - *Choice*: Use `rhai` with an execution cap (`max_operations = 50_000`) and a clean pack contract:
     - `PackManifest`: `id`, `name`, `version`, `sections` (`id`, `label`, `fields`), and `roll_actions` (`id`, `label`, `group`).
     - `PackField`: `id`, `label`, `kind` (`Int { min, max, default }`, `Bool { default }`, `Text { default }`, `DerivedInt`), `default`.
     - Script entrypoints evaluated on a `rhai::Map` copy of sheet values:
       - `compute_derived(sheet) -> Map` returning computed values merged cleanly into read-only derived UI state.
       - `build_roll(sheet, action_id, mode) -> String` (`mode` in `"normal"`, `"advantage"`, `"disadvantage"`) returning a standard `atelier_core::dice` expression such as `2d20kh1+6`.
   - *Rationale*: Reuses existing `atelier-core::dice` parser/evaluator verbatim (`2d20kh1+N`, `2d20kl1+N`), keeps script responsibilities crisp and testable, and avoids cross-platform C compiler dependencies.

2. **Schema v4 generic actor storage & backwards-tolerant snapshots**
   - *Choice*: Add `system_id TEXT NOT NULL DEFAULT 'dnd5e'` to `campaigns`, create `actors` (`id`, `name`, `owner_peer_id`, `sheet_json`, `created_at`, `updated_at`), and add nullable `actor_id INTEGER` to `tokens` (clearing `actor_id` cleanly when deleting an actor). Annotate new snapshot/record fields with `#[serde(default)]` (`system_id` defaulting to `"dnd5e"`).
   - *Rationale*: Works seamlessly when opening legacy v1–v3 SQLite databases and prepares cleanly for future Cortex and Pathfinder packs.

3. **Drawer `[Play | Characters]` mode switch (`atelier-app`)**
   - *Choice*: Add a two-segment toggle (`Play` | `Characters`) at the top of `session_panel` using uniform full-width `theme::show_full_width_subcard` containers, keeping `Play` uncluttered while letting GMs and players manage/assign/link characters and trigger `Normal / Adv / Disadv` checks in `Characters`.
   - *Rationale*: Avoids vertical bloat in `session_panel` while keeping the `Lobby Peers` card visible above or compactly integrated and recording every check straight into `log_entries`.

## Risks / Trade-offs

- **Offline build cache missing `rhai` before first fetch** → Requires one `cargo fetch` outside sandbox during Task 1.1 once approved; subsequent builds run `--offline`.
- **Player edits racing concurrent GM edits in-flight** → Last valid GM-accepted `UpdateActorSheet` wins live; GM validates `owner_peer_id == peer_id` before persisting or broadcasting.
