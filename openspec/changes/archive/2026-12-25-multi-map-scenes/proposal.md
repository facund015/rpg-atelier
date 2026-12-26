# Proposal

## Why

Tracked in GitHub issue #94 (`DEC-015`, resolving `OPEN-007`), single-map scenes force GMs to constantly switch scenes for adjacent rooms, split regions, or layered locations and conflate the campaign map library with scene composition. Replacing single-map scenes with multi-map scenes lets GMs compose multiple maps with independent grids on one canvas while reusing map assets cleanly across arbitrarily named scenes.

## What Changes

- **BREAKING**: Replace single-map scenes completely with multi-map scenes as the sole runtime scene model (SQLite schema v15 with automatic one-way migration of schema v1–v14 campaign databases on open; no legacy scene mode retained).
- Separate the **Campaign Map Library** (`MapRecord`, storing each map image's dimensions, `World`/`Zone` type, and default calibrated grid settings) from **Scenes** (`SceneRecord`, named scenes with camera state and placements) and **Scene Map Placements** (`SceneMapPlacement`, storing `x`, `y`, `scale`, `z_index`, and independent per-placement grid settings seeded from `MapRecord` defaults when placed).
- Add a dedicated **Scenes** button beside **Maps** in `Scene & Tokens` opening a `Scenes` modal (create arbitrarily named scenes, rename, switch, delete with confirmation while keeping at least one scene, and inspect/reorder/focus/remove active placements), and update the `Maps` modal to manage the campaign map library with **`Add to Scene`**.
- Render placed maps in ascending z-order with per-placement clipped grids, topmost-map precedence for token sizing/snapping and ruler snapping/measurement, and GM-only **double-click** map selection showing a highlight border, drag-to-move, and a floating selected-map menu (`Bring Forward`/`Send Back`, `Scale`, per-placement `Grid` calibration, `Remove from Scene`, and a **`Move tokens with map`** toggle defaulting to off).
- Extend P2P protocol and asset streaming so multi-map scenes, map library updates, and all active-scene map assets sync under GM authority with active-scene download priority (`DEC-010`).

### Out of Scope

- Map rotation.
- Fog-of-war or dynamic lighting layers.
- Player-side map selection, dragging, or library editing.

## Capabilities

### New Capabilities

### Modified Capabilities

- `campaign-storage`: Persist normalized multi-map scenes (`scenes`, `maps`, `scene_maps`) and migrate schema v1–v14 single-map databases cleanly to schema v15.
- `battlemap-canvas`: Render z-ordered multi-map scenes with per-map clipped grids, topmost-map snap/ruler precedence, and GM-only double-click map selection/dragging with an optional move-tokens-with-map toggle.
- `desktop-shell`: Repurpose the `Maps` modal as the campaign map library with `Add to Scene`, add a dedicated `Scenes` button and modal beside `Maps`, and add the floating GM selected-map menu.
- `p2p-lobby`: Replicate multi-map scene placements, map library updates, and scene deletions under GM authority, prioritizing active-scene map asset downloads across peers.

## Impact

- `crates/atelier-core/src/campaign.rs` — Schema v15 tables (`maps`, `scene_maps`, rebuilt `scenes`), `MapRecord`, `SceneMapPlacement`, updated `SceneRecord`, `migrate_v14_to_v15`, and CRUD APIs.
- `crates/atelier-net/src/protocol.rs`, `crates/atelier-net/src/session.rs` — Multi-asset `active_assets: Vec<AssetRef>`, `MapUpserted`/`MapDeleted`/`SceneDeleted` broadcasts, and active-scene P2P blob prioritization.
- `crates/atelier-app/src/canvas.rs` — Multi-texture GPU cache (`HashMap<String, CachedMapTexture>`), z-ordered multi-map rendering with per-map clipped grids, topmost-map snap/ruler/token sizing, GM double-click selection/drag, and optional move-tokens-with-map translation.
- `crates/atelier-app/src/main.rs` — `Scenes` HUD button and modal, updated `Maps` library modal (`Add to Scene`), floating GM selected-map menu, multi-map async texture loading, and updated/new tests.
