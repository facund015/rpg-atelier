# Tasks

## 1. Core Fog Model & Storage Migration

- [x] 1.1 Create `crates/atelier-core/src/fog.rs` (exported from `lib.rs`) defining `FogMode`, `FogShape`, `FogOp`, `SceneFogOfWar`, reverse-order `is_point_revealed`, bounding-box intersection helpers, `sanitize()` (finite coords, radius `4.0..=512.0`, point decimation, op/point caps), and `cache_hash()`, with unit tests covering `Rect`, `Polygon`, `Brush`, overlapping reveal/hide order, and sanitization; verify with `RUSTFLAGS="-D warnings" cargo test -p atelier-core fog::tests`.
- [x] 1.2 Add `#[serde(default)] pub fog: SceneFogOfWar` to `SceneRecord`, bump `SCHEMA_VERSION` to `17` with transactional `migrate_v16_to_v17` adding `scenes.fog_json TEXT NOT NULL DEFAULT ''`, add `CampaignStore::update_scene_fog`, add `token_visible_to_player`, and update `compute_public_targets` and `InitiativeState::sanitize_for_players` in `crates/atelier-core/src/campaign.rs`, with unit tests covering v16→v17 migration, fog persistence round-trip, token occlusion, targeting, and initiative filtering; verify with `RUSTFLAGS="-D warnings" cargo test -p atelier-core`.

## 2. P2P Protocol & Authoritative Fog Filtering

- [x] 2.1 Add `GmActionRequest::UpdateSceneFog { scene_id: i64, fog: SceneFogOfWar }` in `crates/atelier-net/src/protocol.rs` and update `crates/atelier-net/src/session.rs` (`snapshot_for_peer`, `ActorUpserted`, `TokenCreated`, `TokenUpdated`, `TokenMoved`, `SceneUpdated` reconciliation, `PublicTargetsUpdated`, `InitiativeUpdated`, and `RemoteMoveToken`) to enforce `token_visible_to_player`, adding P2P tests covering reveal/hide token deltas, crossing fog boundaries while moving, Co-GM acceptance vs standard player rejection, and legacy `SceneRecord` deserialization without `fog`; verify with `RUSTFLAGS="-D warnings" cargo test -p atelier-net --lib`.

## 3. Chunked GPU Fog Renderer & Canvas Interaction

- [x] 3.1 Implement `CanvasTool::Fog` (`Rect`, `Polygon`, `Brush` editing with grid-vertex snap and `Alt` bypass), `FogBrushMode`/`FogShapeTool` state, lazy `1024×1024` world-chunk `256×256` white-plus-alpha GPU texture cache (`LINEAR`, `ClampToEdge`, capped cache size, draw-time tint), and player/preview layer ordering (owned tokens above opaque fog, non-owned fogged tokens occluded) in `crates/atelier-app/src/canvas.rs`, with unit/headless tests covering chunk invalidation, opacity tinting without re-rasterization, tool previews, and owned-token drag inside fog; verify with `RUSTFLAGS="-D warnings" cargo test -p atelier-app canvas::`.

## 4. HUD Controls, Preview Banner & Host/Co-GM Wiring

- [x] 4.1 Wire `CanvasTool::Fog` in `hud_bottom_tools` (GM/Co-GM only, active dot when `scene.fog.enabled`), floating top-right `Fog of War` panel reusing `selected_canvas_menu_layout` (`Enable Fog`, `Reveal`/`Hide`, `Rect`/`Polygon`/`Brush`, brush radius, `Undo` with 32-entry per-scene local stack + `ops.pop()` fallback, `Hide All`, `Reveal All`, `GM Opacity`, `Preview as Player`), persistent `"Player Fog Preview"` exit banner outside `CanvasTool::Fog`, and `GmActionRequest::UpdateSceneFog` host/Co-GM dispatch in `crates/atelier-app/src/main.rs`; verify with `RUSTFLAGS="-D warnings" cargo check -p atelier-app`.

## 5. End-to-End Integration Checks

- [x] 5.1 Add `atelier-app` integration tests exercising GM/Co-GM fog panel rendering, player HUD hiding Fog controls, `Preview as Player` banner and exit button, `Undo`/`Hide All`/`Reveal All` persistence across SQLite reopen, and host fog updates reconciling player token/target/initiative state; run `RUSTFLAGS="-D warnings" cargo test -p atelier-core && RUSTFLAGS="-D warnings" cargo test -p atelier-app && RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features` and confirm all pass with zero warnings.
