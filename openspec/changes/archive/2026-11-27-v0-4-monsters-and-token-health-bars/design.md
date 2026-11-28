## Architecture & Decisions

### 1. Viewer-Scoped Health Bar Privacy on `TokenRecord`
- Store `health_bar: Option<TokenHealthBar>` as an optional, computed wire/render field on `TokenRecord` (not persisted in SQLite).
- `compute_token_health_bar(token, actors, viewer_peer_id)`:
  - When `viewer_peer_id` is `None` (local GM) or `actor_accessible_to(actor, peer_id)` is `true` (owning peer or `"*"`), populate `ratio`, `has_temp_hp`, `current`, `max`, and `temp`.
  - When the viewer does not own the linked actor, populate only `ratio` and `has_temp_hp` while keeping `current: None, max: None, temp: None`.
- On the host (`atelier-net/src/session.rs`), `snapshot_for_peer` and all per-peer `TokenCreated` / `TokenUpdated` / linked `ActorUpserted` broadcasts sanitize `token.health_bar` before leaving the host boundary so unowned creature numbers never cross the wire.

### 2. Numbered Creature Instantiation (`actor_kind: "monster"`)
- `build_creature_sheet_from_compendium` constructs a structured `sheet_json` map (`actor_kind: "monster"`, `hp`, `max_hp`, `temp_hp`, `ac`, `speed`, abilities, defenses, traits, actions, senses, languages, and `compendium_source`).
- GM spawning creates a GM-owned (`owner_peer_id: None`) `ActorRecord` with auto-incremented unique names (`Name`, `Name 2`, ...) and a linked `TokenRecord` scaled by `creature_size_to_token_cells`.

### 3. Canvas Bar & GM Inspector Workflow
- Canvas `draw_tokens` paints a color-coded health bar above any token carrying `health_bar`, showing `{current}/{max}` (plus temp HP when > 0) only when numeric fields are populated, and bar-only otherwise.
- GM Play tab (`Selected Token`) provides quick `-5`, `-1`, `+1`, `+5`, custom Damage/Heal, Temp HP editing, and "Open Sheet"; Characters tab separates `All` / `PCs` / `Monsters & NPCs`, offers "Spawn Token" / "Focus Token", and displays a collapsible creature statblock.
