# Design

## Context

See `proposal.md` for motivation (GitHub issue #94, `DEC-015`, resolving `OPEN-007`). Currently:
- `SceneRecord` (`crates/atelier-core/src/campaign.rs`) merges scene identity, map asset hash, map kind, and grid settings into a single `scenes` table (schema v14).
- `CanvasState` (`crates/atelier-app/src/canvas.rs`) holds a single `map_texture: Option<CachedMapTexture>` drawn at `(0, 0)` with an unclipped global grid.
- `atelier-net` sends a single `active_asset: Option<AssetRef>` in `WireMessage::Welcome` and `ServerBroadcast::SceneUpdated`.
- `Scene & Tokens` (`crates/atelier-app/src/main.rs`) exposes only `Maps (N)` opening `render_maps_popup`, which conflates maps with scenes.

## Goals / Non-Goals

**Goals:**
- Enforce one canonical multi-map scene model across storage, networking, and rendering with automatic schema v14-to-v15 migration.
- Store default grid settings on `MapRecord` and copy them onto each `SceneMapPlacement` on placement so every placed copy has independent grid calibration (including multiple copies of the same map in one scene).
- Keep normal token clicking/dragging frictionless by gating canvas map selection behind a GM-only quick double-click.
- Stream and decode all unique map assets in the active scene concurrently with active-scene priority (`DEC-010`).

**Non-Goals:**
- Map rotation, fog of war, or player-side map editing.
- Keeping any legacy single-map scene struct or compatibility branch at runtime.

## Decisions

### 1. Normalized three-table SQLite schema v15 (`maps`, `scenes`, `scene_maps`)
- `maps`: `id`, `name`, `map_kind` (`world` | `zone`), `grid_kind` (`none` | `square` | `hex`), `grid_size`, `grid_offset_x`, `grid_offset_y`, `unit_per_cell`, `unit_label`, `asset_hash`, `width`, `height`, `created_at`.
- `scenes`: `id`, `name`, `camera_center_x`, `camera_center_y`, `camera_zoom`, `default_grid_size`, `default_unit_per_cell`, `default_unit_label`.
- `scene_maps`: `id`, `scene_id` (FK -> `scenes.id`), `map_id` (FK -> `maps.id`), `x`, `y`, `scale` (clamped `>= 0.1`), `z_index`, `map_kind`, `grid_kind`, `grid_size`, `grid_offset_x`, `grid_offset_y`, `unit_per_cell`, `unit_label` (seeded from `maps` defaults on placement and edited independently per copy; older 7-column v15 databases auto-upgrade and backfill from `maps` on open).
- `CampaignSnapshot` carries `maps: Vec<MapRecord>`, `scenes: Vec<SceneRecord>` (each holding `placements: Vec<SceneMapPlacement>` ordered by `z_index ASC, id ASC`), and `active_scene_id`.
- `migrate_v14_to_v15` runs in one transaction:
  - Creates `maps`, `scene_maps`, and `scenes_v15`.
  - Copies every v14 scene into `scenes_v15` keeping its exact `id`, `name`, camera, and fallback grid defaults.
  - For each v14 scene with a non-null `map_asset_hash`, inserts a `maps` row (populating `width`/`height` from `assets`, defaulting to `1024x1024` if missing) and a `scene_maps` placement at `(0.0, 0.0)`, `scale = 1.0`, `z_index = 0`.
  - Leaves v14 scenes without a map image as zero-placement scenes.
  - Swaps `scenes_v15` in as `scenes` and bumps `schema_meta.version` to `15`.
- *Alternative rejected*: Clean schema break rejecting v14 files — rejected because existing local campaigns and test fixtures should upgrade transparently on open without losing tokens or actors.

### 2. World coordinates, clipped per-map grids, and topmost-map precedence
- For a placement referencing `map`, its world rectangle is:
  - `min = (placement.x, placement.y)`
  - `size = (map.width as f32 * placement.scale, map.height as f32 * placement.scale)`
- Each `Zone` placement clips its grid painter to its screen-space rect using:
  - `eff_grid_size = placement.grid_size * placement.scale`
  - `eff_offset_x = placement.x + placement.grid_offset_x * placement.scale`
  - `eff_offset_y = placement.y + placement.grid_offset_y * placement.scale`
- `World` (`gridless`) placements draw no grid.
- Topmost-map lookup scans `placements` in descending `z_index ASC, id ASC` order (`rev()`) and returns the first placement whose world rect contains `world_pos`.
- Token sizing, token drop snapping, and ruler start/end snapping consult the topmost map under the pointer; empty canvas space and `World` maps stay gridless/free-form. Ruler distance units use the topmost map at the ruler start (or scene fallback defaults when outside any map).
- Default camera framing (`Reset View` / unpositioned scene open) centers on the union bounding box of all active-scene placements (or `(0, 0)` when empty).

### 3. GM double-click selection and `Move tokens with map` state machine
- `CanvasState` tracks:
  - `selected_placement_id: Option<i64>`
  - `dragging_placement_id: Option<i64>`
  - `placement_drag_grab_offset: Vec2`
  - `placement_drag_moved: bool`
  - `move_tokens_with_map: bool` (defaults to `false`; always reset to `false` on deselection or scene switch)
  - `drag_carried_tokens: Vec<(i64, Vec2)>` (captured at drag start for active-scene tokens inside the selected placement's pre-drag world rect when `move_tokens_with_map` is `true`)
- Input precedence (GM only, `Select` tool, `Space` not held):
  1. Single-click / drag on a token always takes precedence over maps (and deselects any selected placement).
  2. Quick double-click (`response.double_clicked_by(PointerButton::Primary)`) on a placed map (when no token is under cursor) sets `selected_placement_id = Some(placement.id)`.
  3. While a placement is selected, primary drag starting inside its bounds drags the placement (and carried tokens if `move_tokens_with_map` is enabled), emitting `CanvasAction::PlacementMoved` (plus `TokenMoved` for each carried token) on release.
  4. `Esc`, clicking empty canvas outside the selected placement, or selecting a token clears `selected_placement_id` and resets `move_tokens_with_map = false`.
- Remote players never run placement selection/drag handlers.
- Selected-map floating menu appears anchored below top-left HUD pills (or stacked below the dice log on narrow viewports) with: truncated map name, layer badge, `Done`, `Move tokens with map` checkbox, `Bring Forward`, `Send Back`, `Scale` `DragValue` (`0.1..=8.0`) + `Reset`, per-placement `Grid` calibration (`Gridless`/`Square`/`Hex`, `Cell`, `Offset` for `Zone` placements), and `Remove from Scene`.

### 4. Multi-texture GPU cache and P2P active-scene asset priority
- Replace `CanvasState::map_texture` with `map_textures: HashMap<String, CachedMapTexture>`.
- Keep thumbnails in `map_thumbnails: HashMap<String, CachedMapTexture>`.
- `sync_active_map_textures` collects unique `asset_hash` values for all placements in the active scene, queues async background decodes for any uncached hashes (tracking `in_flight_map_decodes: HashSet<String>`), and drops stale completions from closed/switched campaigns via generation counter.
- `atelier-net` changes:
  - `WireMessage::Welcome` replaces `active_asset: Option<AssetRef>` with `active_assets: Vec<AssetRef>`.
  - `ServerBroadcast::SceneUpdated` carries `scene: SceneRecord` and `active_assets: Vec<AssetRef>`.
  - Add `ServerBroadcast::SceneDeleted { scene_id: i64, active_scene_id: i64 }`, `ServerBroadcast::MapUpserted { map: MapRecord, asset: Option<AssetRef> }`, and `ServerBroadcast::MapDeleted { map_id: i64 }`.
  - Host tracks `active_assets` for all unique hashes on the active scene and serves them before any inactive library asset requests. Clients check their local LRU cache per hash before pulling missing blobs over `iroh-blobs`.

### 5. HUD separation (`Maps` vs `Scenes`) and auto-placement on drag-drop
- `Scene & Tokens` places `Maps (N)` and `Scenes (M)` buttons side by side above the active scene name.
- `Maps` modal = Campaign Map Library (`Add Map` via `Browse...`/path, `World`/`Zone` groups, thumbnails, rename, delete with confirmation, and `Add to Scene` placing onto the active scene at `(0, 0)` if empty or `(max_x + 48, min_y)` beside existing placements).
- `Scenes` modal = Scene Manager (`New Scene` name input + create button, scene list with placement/token counts, rename, `Display`, delete with confirmation disabled on last scene, and an active-scene `Placed Maps` list with z-order up/down, `Focus`, and `Remove`).
- Dragging and dropping an image file onto the canvas continues to feel seamless by creating the `MapRecord` in the library and placing it onto the active scene at the non-overlapping default position.

## Risks / Trade-offs

- **Large multi-map scenes increasing GPU texture memory** → Cache decoded full-res textures only for hashes referenced by the active scene (evicting unused hashes on scene switch) while keeping `<= 160x160` thumbnails cached for the library modal.
- **Large `atelier-app/src/main.rs` blast radius across existing tests** → Keep helper logic pure (`SceneRecord::topmost_placement_at`, `MapRecord::world_rect`, `CampaignSnapshot::active_scene_asset_hashes`) and migrate tests systematically in Task 4.3.
- **Accidental token drift when dragging maps** → Keep `move_tokens_with_map` strictly `false` by default and reset on deselect so tokens only move when the GM explicitly opts in.
- **Overlapping HUD vs floating selected-map menu** → Anchor the selected-map menu inside the canvas safe area below the top-left/top-right HUD pills and run the existing HUD overlap sweep test with a selected placement active.

## Migration Plan

- One-way automatic SQLite upgrade from v1–v14 to v15 runs inside `CampaignStore::open` inside a transaction before exposing the store to the UI or network layer.
- Rollback is not supported in-app; users keep backups if downgrading binaries below v15.
