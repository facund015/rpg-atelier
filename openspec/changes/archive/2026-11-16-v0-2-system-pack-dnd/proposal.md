# Proposal

## Why

With the map-first v0.1 core, persistent P2P profiles, and layout polish complete, RPG Atelier's next milestone per `DEC-008` is the first multi-system TTRPG pack (`D&D`) backed by a system-agnostic pack engine and sandboxed `Rhai` scripting. Locking in `rhai` (pure Rust, zero C toolchain requirements across Windows 11, macOS ARM, and Linux) lets campaigns store dynamic character sheets, evaluate derived stats and advantage/disadvantage checks via scripts rather than hardcoded Rust rules, and assign characters to players by persistent `PeerInfo.id`.

## What Changes

- Lock `scripting_crate: decided` to `rhai` in `DEC-008` and add a system-agnostic `system_pack` engine in `atelier-core` combining declarative sheet schemas (`fields`, `sections`, `roll_actions`) with sandboxed `Rhai` execution (`max_operations` limit).
- Bundle a built-in data + `Rhai` starter **D&D** pack (`"dnd5e"`: level, proficiency bonus, abilities STR–CHA with derived modifiers, HP/AC, core skills, and clickable Normal / Advantage / Disadvantage checks) keeping core Rust structs free of D&D fields.
- Upgrade `CampaignStore` (`SCHEMA_VERSION = 4`) to persist `system_id` on campaigns, `actors` (`id`, `name`, `owner_peer_id`, generic `sheet_json`, timestamps), and optional `actor_id` token links, migrating v1–v3 databases safely.
- Extend `atelier-net` wire messages and GM authority so hosts can create, delete, and assign actors to persistent player `PeerInfo.id`s, while players can edit and roll checks for their own assigned characters live.
- Add a `[Play | Characters]` switcher inside the right `session_panel` in `atelier-app` rendering the schema-driven character sheet, `Adv / Normal / Disadv` roll mode, one-click check rolls, peer assignment, and optional token linking.

## Capabilities

### New Capabilities
- `system-packs`: Declarative TTRPG system pack loading, sandboxed `Rhai` derived-stat and roll evaluation, and the built-in D&D starter pack.

### Modified Capabilities
- `campaign-storage`: Store campaign `system_id`, system-agnostic `actors` JSON sheets with `owner_peer_id`, and optional token `actor_id` links with automatic schema v4 migration.
- `p2p-lobby`: Replicate actor creation, updates, deletion, and check rolls while enforcing GM authority on ownership assignment and restricting player edits to assigned characters.
- `desktop-shell`: Provide a `[Play | Characters]` view in the session drawer for managing characters, linking tokens, assigning peer owners, viewing Rhai-computed values, and triggering Advantage/Normal/Disadvantage rolls.

## Impact

- `Cargo.toml` & `crates/atelier-core`: Add `rhai`, new `system_pack` module, and schema v4 `actors` / `actor_id` persistence in `campaign.rs`.
- `crates/atelier-net`: Extend `ClientRequest`, `ServerBroadcast`, `HostCommand`, and host ownership enforcement in `protocol.rs` and `session.rs`.
- `crates/atelier-app`: Add `Characters` view inside `session_panel` (`main.rs`), token <-> actor linking, and one-click sheet check rolling.
- `vault/10-Decisions/DEC-008 System Pack Depth and Rollout.md`: Confirm `rhai` (`scripting_crate: decided`).
