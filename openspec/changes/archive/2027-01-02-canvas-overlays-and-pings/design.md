# Design

## Context

See `proposal.md` for motivation and scope. Existing battlemap architecture provides `SceneRecord` with per-scene `fog: SceneFogOfWar` stored in `scenes.fog_json` (schema v17), `snap_to_nearest_center_or_vertex` in `atelier-core::grid`, `show_selected_canvas_menu_area` in `atelier-app::main`, and host-authoritative request handling through `atelier-net::session` and `AtelierApp::handle_net_event` (also driven by the background host pump).

## Goals / Non-Goals

**Goals:**
- Keep all geometry, sanitization, bounds, hit-testing, and mutation rules in a single pure core module (`atelier-core::overlays`) reused by storage, networking, and canvas UI.
- Support concurrent multi-user template and drawing edits without full-state overwrite races.
- Preserve existing Fog of War privacy semantics: unrevealed overlays are occluded for standard players (and GM `Preview as Player`), while pings remain visible above fog and tokens.
- Avoid idle frame churn once ping animations expire.

**Non-Goals:**
- Adding text rendering, curved Bézier spline editing, or multi-select lasso for templates/drawings.
- Modifying Fog of War rasterization or chunk cache behavior.
- Persisting pings or camera-pull events to disk.

## Decisions

### 1. Core data model and atomic operation enum (`crates/atelier-core/src/overlays.rs`)
- Define:
  - `MAX_SCENE_TEMPLATES = 128`, `MAX_SCENE_DRAWINGS = 512`, `MAX_DRAWING_POINTS = 1024`, `MIN_STROKE_WIDTH = 2.0`, `MAX_STROKE_WIDTH = 16.0`, `MAX_LINE_WIDTH_CELLS = 10.0`, `MIN_LINE_WIDTH_CELLS = 0.25`.
  - `AoeShape`:
    - `Circle { origin: [f32; 2], radius: f32 }`
    - `Cone { origin: [f32; 2], target: [f32; 2], angle_deg: f32 }` (UI presets `53.0`, `60.0`, `90.0`; sanitized clamp `15.0..=170.0`)
    - `Line { origin: [f32; 2], target: [f32; 2], width: f32 }` (`width` stored in world units derived from selected cell width at placement time)
    - `Square { min_x: f32, min_y: f32, max_x: f32, max_y: f32 }`
  - `AoeTemplate { id: u64, owner_peer_id: String, color: String, shape: AoeShape }`
  - `FreehandStroke { id: u64, owner_peer_id: String, color: String, width: f32, points: Vec<[f32; 2]> }`
  - `SceneOverlays { next_id: u64, templates: Vec<AoeTemplate>, drawings: Vec<FreehandStroke> }` (default `next_id: 1`, empty vectors)
  - `SceneOverlayOp`:
    - `AddTemplate { shape: AoeShape, color: String }`
    - `UpdateTemplate { id: u64, shape: AoeShape, color: String }`
    - `MoveTemplate { id: u64, dx: f32, dy: f32 }`
    - `DeleteTemplate { id: u64 }`
    - `ClearTemplates { all: bool }`
    - `AddDrawing { color: String, width: f32, points: Vec<[f32; 2]> }`
    - `DeleteDrawing { id: u64 }`
    - `ClearDrawings { all: bool }`
- **Why atomic ops instead of replacing the entire `SceneOverlays` blob?** Unlike GM-only Fog of War, all peers can add templates and draw simultaneously. Sending `SceneOverlayOp` lets the host assign monotonic `id`s and verified `owner_peer_id`s sequentially without concurrent clients clobbering each other's additions.
- `SceneOverlays::apply_op(&mut self, op: SceneOverlayOp, actor_peer_id: &str, is_gm_or_co_gm: bool) -> Result<(), String>`:
  - Stamps `actor_peer_id` on `AddTemplate` and `AddDrawing`, sanitizes geometry/color/width/decimation, and rejects over-cap inserts (`templates.len() >= MAX_SCENE_TEMPLATES` or `drawings.len() >= MAX_SCENE_DRAWINGS`).
  - Checks `is_gm_or_co_gm || item.owner_peer_id == actor_peer_id` on `MoveTemplate`, `DeleteTemplate`, and `DeleteDrawing`.
  - Rejects `Clear* { all: true }` unless `is_gm_or_co_gm`; otherwise removes only matching `owner_peer_id` items.
- **Undo strategy:** Because Undo operates on shared live state, pressing `Undo` emits `DeleteTemplate { id }` or `DeleteDrawing { id }` for the highest `id` owned by the local peer (or any highest `id` when GM/Co-GM uses Undo), avoiding stale snapshot stacks across concurrent users.
- Provide `hit_test_template` and `hit_test_stroke` (using point-to-segment distance plus half stroke width and tolerance scaled by `1.0 / zoom`) for moving/deleting templates and erasing strokes.
- Color normalization accepts `#RRGGBB` (case-insensitive) and rejects/replaces invalid strings with a safe default (`#D4A34F`).
- Point decimation reuses a minimum world-space step (`(width * 0.6).clamp(2.0, 12.0)`) and preserves the stroke's final point.

### 2. SQLite persistence and schema v18 (`crates/atelier-core/src/campaign.rs`)
- Bump `SCHEMA_VERSION` from `17` to `18`.
- Add `overlays_json TEXT NOT NULL DEFAULT ''` column to `scenes` table definition and `migrate_v17_to_v18` (idempotent `PRAGMA table_info(scenes)` check mirroring `migrate_v16_to_v17`).
- Add `#[serde(default)] pub overlays: SceneOverlays` to `SceneRecord` so older wire frames and JSON decode cleanly.
- Add `CampaignStore::update_scene_overlays(&self, scene_id: i64, overlays: &SceneOverlays) -> Result<SceneOverlays, StorageError>` storing `""` when empty and sanitized JSON otherwise.
- Reopen and `load_snapshot` deserialize `overlays_json` with fallback to `SceneOverlays::default()` and sanitize defensively.

### 3. P2P protocol and session routing (`crates/atelier-net/src/protocol.rs`, `session.rs`)
- `ClientRequest`:
  - `MutateSceneOverlay { scene_id: i64, op: SceneOverlayOp }`
  - `SendPing { scene_id: i64, x: f32, y: f32, pull_camera: bool }`
- `ServerBroadcast`:
  - `SceneOverlaysUpdated { scene_id: i64, overlays: SceneOverlays }`
  - `PingEmitted { scene_id: i64, peer_id: String, nickname: String, color: String, x: f32, y: f32, pull_camera: bool }`
- `NetEvent`:
  - `RemoteMutateSceneOverlay { peer_id: String, scene_id: i64, op: SceneOverlayOp }`
  - `RemoteSendPing { peer_id: String, nickname: String, color: String, scene_id: i64, x: f32, y: f32, pull_camera: bool }`
- Host validation in `session.rs`:
  - Track `ping_last_seen: Arc<Mutex<HashMap<String, tokio::time::Instant>>>` per peer. Drop or reject `SendPing` arriving within `300 ms` of that peer's previous accepted ping; validate `x.is_finite() && y.is_finite()`.
  - Reject `SendPing` with `pull_camera: true` if `!is_co_gm` before emitting `RemoteSendPing`.
  - Forward `MutateSceneOverlay` to `RemoteMutateSceneOverlay` for host application (and mirror-handle in `AtelierApp::handle_net_event` so both live hosting and headless background host pump work identically).
  - Broadcast `SceneOverlaysUpdated` and `PingEmitted` to all peers (`broadcast_all`).
- Note on Fog occlusion: overlays and pings are broadcast to all peers; client rendering places templates and drawings beneath opaque Fog of War (matching player-like fog sightlines), while pings render above fog and tokens.

### 4. Canvas rendering order, input state machine, and HUD (`crates/atelier-app/src/canvas.rs`, `main.rs`)
- Extend `CanvasTool`: `Select`, `AreaSelect`, `Ruler`, `Template`, `Draw`, `Fog`.
- Add helper enums on `CanvasState`:
  - `AoeToolKind { Circle, Cone, Line, Square }` (default `Circle`)
  - `DrawToolMode { Pen, Erase }` (default `Pen`)
  - `ActivePing { scene_id: i64, world: Pos2, color: Color32, nickname: String, started_at: f64, pull_camera: bool }` (duration `PING_DURATION_SECS = 2.4`)
- Extend `CanvasAction`:
  - `OverlayOpCommitted(SceneOverlayOp)`
  - `PingRequested { x: f32, y: f32, pull_camera: bool }`
- Exact render z-order inside `CanvasState::show`:
  1. Canvas background and placed maps with per-map clipped grids.
  2. Committed AoE templates and freehand drawings (plus live placement/stroke preview).
  3. Non-owned visible tokens (when opaque player/preview fog is active) OR all tokens (GM translucent fog).
  4. Fog of War overlay (opaque when `!fog_viewer_is_gm || fog_preview_as_player`, translucent for GM).
  5. Owned tokens (when opaque player/preview fog is active).
  6. Marquee selection, active ruler / hover snap preview, and Fog tool preview.
  7. Active animated map pings (concentric expanding rings + nickname pill above fog and tokens).
- **Ping gesture isolation**:
  - `Shift+Click` (from any tool, when `!space_held`) intercepts primary click without committing a ruler drag, fog shape, template, stroke, or token selection. If `Alt` is also held and `has_gm_access`, emits `pull_camera: true`.
  - In `Select` tool, track `ping_hold: Option<(Pos2, f64)>` (`screen_pos`, `started_at`). If the primary press stays down `>= 0.35 s` without dragging a token or placed map and drifts `< 6.0 px`, trigger a ping once (`ping_hold_fired = true`), request repaint while active, and suppress the trailing click release.
  - While `!active_pings.is_empty()`, prune expired pings (`now - started_at >= 2.4`) and call `ctx.request_repaint_after(Duration::from_millis(16))` only while at least one ping remains alive.
  - Camera-pull pings animate `CanvasState::camera.center` via `CameraPanAnim` (`0.45 s` cubic ease-out, negative `started_at` sentinel stamped on first painted frame) and cancel immediately on manual pan, scroll/pinch zoom, reset, or scene switch.
- **AoE template placement (`CanvasTool::Template`) & editing (`CanvasTool::Select`)**:
  - `AoE` tool is dedicated to placing new templates: origin anchored from `press_origin` snapped via `snap_to_nearest_center_or_vertex` (unless `Alt`, `!snap_to_grid`, or gridless). Dragging defines radius (`Circle`), direction + length (`Cone` / `Line`), or opposite corner (`Square`).
  - `Select` tool selects, drags (snapping origin unless `Alt` is held), and deletes (`Delete`/`Backspace`, gated on `!egui_wants_keyboard_input()`) editable templates beneath tokens and selected placed maps.
  - Selecting a template in `Select` opens the floating `Selected AoE` edit menu (`render_selected_template_menu`) reusing `show_selected_canvas_menu_area` with live tabletop-unit `DragValue`s, Cone angle presets, Cone/Line rotation, color swatches, and `Delete AoE`, committing `SceneOverlayOp::UpdateTemplate`.
- **General Settings `Keybinds` tab**:
  - Read-only `SettingsTab::Keybinds` listing Map Pings (`Shift + Click`, stationary `Select` hold, GM/Co-GM `Shift + Alt + Click`), Canvas Navigation, and Tools & Editing shortcuts. Remapping is tracked in GitHub Issue #138.
- **Drawing interaction (`CanvasTool::Draw`)**:
  - `Pen` records decimated world points on primary drag and emits `AddDrawing` on release.
  - `Erase` highlights/deletes the topmost editable stroke under click or drag-sweep using `hit_test_stroke`, emitting `DeleteDrawing`.
- **Bottom HUD toolbar & floating menus**:
  - Reuse compact `theme::hud_pill_frame()` and `show_selected_canvas_menu_area` for `AoE Templates` and `Drawing` floating menus (same layout helper as `Fog of War` and selected token/map menus).
  - Bottom toolbar buttons stay concise (`Select`, `Area`, `Ruler`, `AoE`, `Draw`, GM-only `Fog`, `Snap`, input mode, zoom, `Reset`) with icons and tight spacing so `hud_overlays_remain_non_overlapping_across_resize_sweep` passes across `900..=1360` widths.
  - Use a shared preset swatch array (`#D4A34F`, `#E56B6F`, `#4F8CF5`, `#48B884`, `#9B7BEA`, `#D9824C`, `#ECEDF4`) for both templates and drawings.

## Risks / Trade-offs

- **Players seeing hidden room shapes via overlay sync**: Even though the client renders templates/drawings under opaque Fog of War, their coordinates are present in `SceneOverlaysUpdated` (consistent with client-side Fog of War geometry in the current cloudless architecture). Filtering overlay payloads server-side would require geometric clipping against fog ops; this is deferred unless threat modeling requires it.
- **Bottom toolbar crowding at `900 px` window width (`~560 px` canvas width)**: Adding `AoE` and `Draw` pills increases toolbar width. Mitigation: use compact icon+short label (`AoE`, `Draw`) and verify exact bounding rects in `hud_overlays_remain_non_overlapping_across_resize_sweep`.
- **Long-press ping colliding with token drag hold**: Mitigation: start `ping_hold` only when the initial press hits empty canvas/map (no grabbed token or dragged placement) and cancel it on `>= 6 px` movement or `space_held`.
- **Rapid mouse-wheel or freehand brush spam**: Mitigation: decimate strokes on both client and core sanitizer and cap templates (`128`), drawings (`512`), and points per stroke (`1024`).

## Migration Plan

- Forward-only SQLite migration `v17 -> v18` adds `scenes.overlays_json TEXT NOT NULL DEFAULT ''` inside a transaction. Existing databases open automatically with empty overlays and zero data loss.
- Wire compatibility uses `#[serde(default)]` on `SceneRecord.overlays`. Older peers omit the field and deserialize empty overlays without crashing.
