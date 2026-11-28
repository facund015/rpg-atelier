## Why

Game Masters need to instantiate structured creatures directly from external compendium packs onto scenes as sized tokens, adjust creature hit points quickly during play, and display health bars on canvas tokens while keeping enemy exact hit point totals private from player clients.

## What Changes

- Add computed transient `TokenHealthBar` metadata to `TokenRecord` (`ratio`, `has_temp_hp`, optional `current`/`max`/`temp`) with pure core helpers for HP extraction, HP delta adjustment, temp HP assignment, creature size mapping, and viewer-scoped privacy calculation.
- Add `build_creature_sheet_from_compendium` in `atelier-core` to convert structured creature compendium entries into GM-owned campaign `ActorRecord` sheets (`actor_kind: "monster"`).
- Replicate viewer-sanitized `health_bar` payloads in `atelier-net` (`Welcome`, `TokenCreated`, `TokenUpdated`, and linked `ActorUpserted` fan-outs) so remote players receive exact numbers only for accessible owned/shared characters and ratio-only bars for unowned creatures/NPCs.
- Render canvas health bars above linked tokens (with numeric text only when `current`/`max` are present) and add GM bestiary controls in `atelier-app`: "Spawn Monster" in Compendium Browser, quick HP delta / Temp HP controls + "Open Sheet" in Selected Token Inspector, actor category filters + "Spawn Token" / collapsible statblock in Characters tab.

## Impact

- Modified: `crates/atelier-core/src/campaign.rs`, `crates/atelier-core/src/compendium.rs`, `crates/atelier-net/src/session.rs`, `crates/atelier-app/src/canvas.rs`, `crates/atelier-app/src/main.rs`.
- No SQLite schema migration or cloud dependency required (`health_bar` is derived from linked actor state).
