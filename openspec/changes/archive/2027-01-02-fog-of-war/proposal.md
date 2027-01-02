# Proposal

## Why

Issue #126 requests GM-controlled Fog of War synced to connected players. Currently, maps only support per-token visibility toggles (`visible_to_players`), so GMs cannot conceal unexplored areas of a battlemap or automatically hide enemy tokens inside unrevealed regions as the party explores. Adding per-scene Fog of War with authoritative P2P token filtering lets GMs and Co-GMs control spatial discovery smoothly while preserving full privacy on player clients.

## What Changes

- **Per-Scene Fog of War Data Model & Persistence (`atelier-core`)**:
  - Add pure world-space fog geometry (`SceneFogOfWar` with `enabled`, `default_hidden`, and ordered `ops: Vec<FogOp>` supporting `Rect`, `Polygon`, and `Brush` shapes in `Reveal` or `Hide` mode), plus point-query, sanitization, decimation, and cache-hash helpers in a new `crates/atelier-core/src/fog.rs` module.
  - Persist `scenes.fog_json` in SQLite schema v17 with transactional migration from schema v1–v16 (`fog` disabled by default on existing scenes) and `CampaignStore::update_scene_fog`.
- **GM/Co-GM Fog Editing Tools & Chunked GPU Renderer (`atelier-app`)**:
  - Add a GM/Co-GM-only `Fog` canvas tool (`hud_bottom_tools`) with a floating `Fog of War` panel reusing the top-right canvas menu layout: `Enable Fog`, `Reveal`/`Hide` mode, `Rect`/`Polygon`/`Brush` shapes, brush radius slider, optional grid-vertex snapping (`Alt` free-form bypass), `Hide All`, `Reveal All`, `Undo`, GM opacity slider (`15%..=90%`, default `55%`), and `Preview as Player` toggle (showing an exit banner when active outside the `Fog` tool).
  - Render fog via a lazy chunked GPU alpha mask (`1024×1024` world chunks rasterized on demand to `256×256` white-plus-alpha textures tinted at draw time) so panning, zooming, opacity dragging, and preview toggling avoid CPU re-rasterization.
- **Authoritative Token Occlusion & P2P Sync (`atelier-net` & `atelier-app`)**:
  - Add `GmActionRequest::UpdateSceneFog { scene_id, fog }` authorized for Host and Co-GMs only (standard players rejected).
  - Add `#[serde(default)] pub fog: SceneFogOfWar` on `SceneRecord` for backward-compatible wire serialization.
  - Enforce `token_visible_to_player` across `Welcome`, `SnapshotReplaced`, `SceneUpdated`, `TokenCreated`, `TokenUpdated`, `TokenMoved`, `ActorUpserted`, `RemoteMoveToken`, `compute_public_targets`, and `InitiativeState::sanitize_for_players`: non-owned tokens whose centers sit in fogged areas are hidden from standard players across canvas, targeting, P2P updates, and initiative (for unowned/non-PC tokens), while players' own owned tokens remain visible and draggable above opaque player fog.

### Out of Scope

- Dynamic token vision radii, darkvision ranges, or wall-based line-of-sight raycasting.
- AoE templates, map pings, and freehand annotations (Issue #127).
- Token condition badges and status markers (Issue #128).
- GM handouts and campaign journal (Issue #129).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `battlemap-canvas`: Add GM/Co-GM Fog of War editing tools, chunked GPU overlay rendering, opacity/preview controls, and player-side occlusion of non-owned tokens while keeping owned tokens visible and draggable.
- `campaign-storage`: Persist per-scene `SceneFogOfWar` JSON in SQLite schema v17 with clean migration from v1–v16.
- `p2p-lobby`: Add Host/Co-GM-authorized `UpdateSceneFog` replication and fog-aware token/target privacy enforcement across snapshots and live broadcasts.
- `initiative-tracker`: Extend `sanitize_for_players` to omit unowned/non-PC active-scene tokens occluded by active fog until revealed.

## Impact

- `crates/atelier-core`: New `src/fog.rs`, schema v17 migration and `SceneRecord.fog` + `update_scene_fog` + `token_visible_to_player` in `src/campaign.rs`.
- `crates/atelier-net`: `GmActionRequest::UpdateSceneFog` in `src/protocol.rs`; fog-aware snapshot and broadcast filtering in `src/session.rs`.
- `crates/atelier-app`: Chunked GPU fog cache, `CanvasTool::Fog` input/rendering, and layer ordering in `src/canvas.rs`; HUD controls, `Fog of War` panel, preview banner, undo stack, and `UpdateSceneFog` dispatch in `src/main.rs`.
- Zero new crate dependencies; `--no-default-features` builds remain warning-free.
