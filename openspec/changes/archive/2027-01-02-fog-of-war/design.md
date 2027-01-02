# Design

## Context

See `proposal.md` for motivation and scope. Today each `SceneRecord` stores placements, grids, and camera state in SQLite schema v16 (`maps`, `scenes`, `scene_maps`, `co_gms`), and player privacy relies solely on `TokenRecord.visible_to_players` and `ActorRecord.owner_peer_id` inside `atelier-net/src/session.rs`, `compute_public_targets`, and `InitiativeState::sanitize_for_players`.

## Goals / Non-Goals

**Goals:**
- Provide fast, zero-dependency world-space Fog of War editing (`Rect`, `Polygon`, `Brush`) with deterministic exact hit-testing shared by the host, client, and GPU renderer.
- Keep pan, zoom, GM opacity dragging, and `Preview as Player` toggling free of CPU rasterization via lazy chunked alpha textures.
- Reuse a single authoritative token visibility predicate across snapshot filtering, broadcasts, targeting, remote moves, and initiative sanitization.

**Non-Goals:**
- Dynamic vision polygons, wall segments, or line-of-sight raycasting.
- Changing how `visible_to_players == false` behaves (manual hide always overrides revealed fog).

## Decisions

### 1. Pure World-Space Fog Model (`crates/atelier-core/src/fog.rs`)
- Define `FogMode` (`Reveal`, `Hide`), `FogShape` (`Rect { min_x, min_y, max_x, max_y }`, `Polygon { points: Vec<[f32; 2]> }`, `Brush { radius: f32, points: Vec<[f32; 2]> }`), `FogOp { mode, shape }`, and `SceneFogOfWar { enabled: bool, default_hidden: bool, ops: Vec<FogOp> }` (default: `enabled: false, default_hidden: true, ops: []`).
- **Evaluation**: `is_point_revealed(x, y)` returns `true` when `!enabled`; otherwise walks `ops` in reverse order and returns `op.mode == Reveal` on the first shape hit, falling back to `!default_hidden`.
  - `Rect`: axis-aligned inclusive bounds check.
  - `Polygon`: even-odd ray casting across vertices.
  - `Brush`: point-to-segment distance `<= radius` (single-point dab handled as a circle check).
- **Sanitization & Bounds**: Clamp brush radius to `4.0..=512.0`, drop non-finite coordinates, normalize rect min/max, require `>= 3` vertices for polygons and `>= 1` point for brushes, decimate near-duplicate brush points (`< radius * 0.2`), cap points per op (e.g. `1024` brush, `256` polygon) and total ops (`2048`), keeping memory and JSON payload sizes bounded.
- **Cache Hash**: Deterministic 64-bit hash (`cache_hash(&self) -> u64`) over `enabled`, `default_hidden`, and quantized op fields so the canvas invalidates chunk textures only when fog data actually changes.
- **Alternative Considered**: Raster bitmap stored as a PNG blob in SQLite. Rejected because multi-map scenes have unbounded world coordinates and vector ops allow exact lossless `Undo`, tiny payloads, and fast server-side point queries.

### 2. SQLite Schema v17 & Backward Compatibility (`crates/atelier-core/src/campaign.rs`)
- Bump `SCHEMA_VERSION` from `16` to `17` and add `fog_json TEXT NOT NULL DEFAULT ''` to `scenes`.
- `migrate_v16_to_v17` adds the column transactionally; empty or invalid `fog_json` deserializes to `SceneFogOfWar::default()` (`enabled: false`).
- Add `#[serde(default)] pub fog: SceneFogOfWar` to `SceneRecord` so older wire payloads deserialize safely.
- Add `CampaignStore::update_scene_fog(&self, scene_id: i64, fog: &SceneFogOfWar) -> Result<SceneFogOfWar, StorageError>` storing sanitized JSON.

### 3. Single Authoritative Visibility Predicate & P2P Filtering (`atelier-core` + `atelier-net`)
- Add `token_visible_to_player(token: &TokenRecord, scenes: &[SceneRecord], actors: &[ActorRecord], viewer_peer_id: &str) -> bool`:
  - Returns `false` if `!token.visible_to_players` (manual GM hide always wins).
  - Returns `true` if `token.actor_id` references an actor accessible to `viewer_peer_id` (`actor_accessible_to`) — ensuring players always see and can drag their own tokens inside fog.
  - Otherwise checks the token's scene fog: returns `scene.fog.is_point_revealed(token.x, token.y)`.
- Add `GmActionRequest::UpdateSceneFog { scene_id: i64, fog: SceneFogOfWar }` in `crates/atelier-net/src/protocol.rs`. Host accepts from Host or Co-GM, persists via `update_scene_fog`, broadcasts `SceneUpdated`, and triggers per-peer visibility reconciliation:
  - **`snapshot_for_peer`** (`Welcome` & `SnapshotReplaced`): filters `tokens` with `token_visible_to_player` for non-Co-GM peers.
  - **`ActorUpserted` / `TokenCreated` / `TokenUpdated`**: uses `token_visible_to_player`; sends `TokenDeleted` on `TokenUpdated` when a previously visible token becomes hidden for that peer.
  - **`TokenMoved`**: when the active scene has `fog.enabled`, send `AssetAvailable` (if portrait exists) + `TokenUpdated` when visible to the peer, or `TokenDeleted` when hidden, avoiding stale position diffs when tokens cross fog edges. When fog is disabled, keep existing lightweight `TokenMoved`.
  - **`SceneUpdated`**: on host broadcast, reconcile per-peer `TokenUpdated` / `TokenDeleted` deltas for active-scene tokens whose fog visibility changed, plus `PublicTargetsUpdated` and sanitized `InitiativeUpdated` when affected.
  - **`RemoteMoveToken`**: verify `token_visible_to_player` (or `is_co_gm`) before allowing remote movement, preventing blind dragging of fogged non-owned tokens.
  - **`compute_public_targets`**: unowned actors require at least one active-scene token where `token.visible_to_players && scene.fog.is_point_revealed(token.x, token.y)`.
  - **`InitiativeState::sanitize_for_players`**: accept `scenes: &[SceneRecord]` (or active `Option<&SceneFogOfWar>`) and `actors: &[ActorRecord]` so unowned/non-PC active-scene tokens occluded by fog are omitted from player initiative (showing `"Hidden Turn"` if active), while PC actors stay visible in turn order.

### 4. Chunked GPU Fog Renderer (`crates/atelier-app/src/canvas.rs`)
- Partition world space into `512.0`-unit square chunks (`FOG_CHUNK_WORLD_SIZE = 512.0`) rasterized lazily into `512×512` RGBA `TextureHandle`s (`FOG_CHUNK_TEX_SIZE = 512`, `1.0` world unit/texel, `LINEAR` filtering, `ClampToEdge` wrap) with analytic SDF smoothstep edge antialiasing (`FOG_AA_WIDTH = 2.0`).
- Each texel is white `(255, 255, 255, alpha)` where `alpha = 0` for revealed, `alpha = 255` for fogged, and smoothstep-interpolated across edges (`min`/`max` union prevents joint notches). At draw time, pass `fog_tint = Color32::from_rgba_unmultiplied(r, g, b, tint_alpha)` (opaque dark color for players/preview; user GM opacity `15%..=90%` for GM/Co-GM). Because tint happens on the GPU, changing opacity, toggling preview, panning, or zooming never re-rasterizes chunks.
- **Fast paths**: Compute each op's world bounding box padded by `FOG_AA_WIDTH`; only rasterize chunks inside the viewport that intersect at least one op. Untouched visible chunks either draw a solid tinted `rect_filled` (when `default_hidden`) or are skipped entirely (when `!default_hidden`). Cap cached textures (`96` chunks) and clear/invalidate by `(scene_id, fog_cache_hash)`. Active brush preview strokes render into a single bounded SDF texture drawn in one tinted pass so curved highlights never break or double-blend.
- **Layer order**:
  1. Map placements and clipped grids.
  2. Tokens behind fog: all tokens for GM/Co-GM (non-preview); only visible non-owned tokens for player/preview.
  3. Fog overlay (using `fog_tint`).
  4. Player's owned tokens above fog (player view only, so owned tokens stay crisp and draggable inside fog).
  5. Active fog edit preview (`Rect` drag, `Polygon` rubber-band + vertex handles, `Brush` cursor circle), marquee selection, and ruler.

### 5. HUD & Interaction Design (`crates/atelier-app/src/main.rs`)
- Add `CanvasTool::Fog` (visible only when `has_gm_access()`) to `hud_bottom_tools` with an active badge/dot when `scene.fog.enabled`.
- Reuse `selected_canvas_menu_layout` for the floating top-right `Fog of War` panel when `CanvasTool::Fog` is active (clearing token and placement selection when entering `Fog` tool):
  - `Enable Fog` checkbox
  - `Reveal` / `Hide` segmented toggle
  - `Rect` / `Polygon` / `Brush` segmented toggle + brush radius slider (`16..=256` world units)
  - Optional `Snap` (reusing `canvas.snap_to_grid` for grid vertices, bypassed with `Alt`)
  - `Undo` button (per-scene local undo stack capped at `32` snapshots; falls back to popping last op), `Hide All`, `Reveal All`
  - `GM Opacity` slider (`15%..=90%`, default `55%`)
  - `Preview as Player` toggle
- When `Preview as Player` is on and `canvas.tool != CanvasTool::Fog`, show a compact `"Player Fog Preview"` banner with an `Exit` button so the GM never forgets preview mode is active.

## Risks / Trade-offs

- **Risk: Unbounded brush strokes inflating SQLite and wire frames** → Mitigation: decimate consecutive points closer than `radius * 0.2`, cap points per op and total ops in `SceneFogOfWar::sanitize()`.
- **Risk: Memory spikes on large multi-map scenes with empty space** → Mitigation: lazy viewport-only chunk rasterization skipping chunks with zero intersecting ops, plus bounded LRU/cap (`128` chunks).
- **Risk: Visible seams between adjacent fog chunks when zooming** → Mitigation: `TextureWrapMode::ClampToEdge`, shared exact `world_to_screen` boundary projection, and solid fallback for untouched chunks.
- **Risk: `TokenMoved` leaving stale tokens visible or hidden across fog edges** → Mitigation: send `TokenUpdated` / `TokenDeleted` on fog-enabled scenes instead of raw `TokenMoved` for non-Co-GM peers.
- **Risk: Older peers omitting `SceneRecord.fog`** → Mitigation: `#[serde(default)]` defaults missing fog to disabled (`enabled: false`).
