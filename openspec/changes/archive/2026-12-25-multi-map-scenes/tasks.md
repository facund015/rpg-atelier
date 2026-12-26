# Tasks

## 1. Core Storage & Schema v15 (`atelier-core`)

- [x] 1.1 Define `MapRecord`, `SceneMapPlacement`, updated `SceneRecord` (no legacy single-map fields), and `CampaignSnapshot.maps` in `crates/atelier-core/src/campaign.rs`, including helpers (`map_by_id`, `active_scene_asset_hashes`, world-rect calculation, and topmost-placement lookup), verified with `cargo check -p atelier-core`.
- [x] 1.2 Bump `SCHEMA_VERSION` to `15`, implement transactional `migrate_v14_to_v15` (converting imaged scenes into `maps` + `(0, 0)` `scene_maps` placements and blank scenes into empty scenes while preserving scene IDs, tokens, actors, logs, and camera), and add CRUD APIs (`create_map`, `update_map`, `delete_map`, `create_scene`, `rename_scene`, `delete_scene`, `add_map_to_scene`, `update_scene_map_placement`, `reorder_scene_map_placement`, `remove_map_from_scene`).
- [x] 1.3 Add and update `atelier-core` unit tests covering schema v15 create/reopen, v14-to-v15 migration (imaged + blank scenes), map reuse across scenes, independent per-placement grid calibration edits, legacy v15 `scene_maps` backfill, placement reorder/removal, and map deletion cascading only placements; verify `cargo test -p atelier-core`.

## 2. P2P Protocol & Active-Scene Asset Priority (`atelier-net`)

- [x] 2.1 Update `WireMessage::Welcome` and `ServerBroadcast` in `crates/atelier-net/src/protocol.rs` and `crates/atelier-net/src/session.rs` to send `active_assets: Vec<AssetRef>`, add `SceneDeleted`, `MapUpserted`, and `MapDeleted`, and prioritize downloading all unique active-scene map blobs before inactive library maps while reusing the bounded local LRU disk cache.
- [x] 2.2 Add and update `atelier-net` integration tests verifying multi-map `Welcome`, live `SceneUpdated`/`MapUpserted`/`MapDeleted`/`SceneDeleted` replication, unauthorized remote mutation rejection, and multi-asset P2P transfer; verify `cargo test -p atelier-net -- --test-threads=1`.

## 3. Multi-Map Canvas & Double-Click Map Editing (`atelier-app/src/canvas.rs`)

- [x] 3.1 Replace single `map_texture` with `map_textures: HashMap<String, CachedMapTexture>` in `crates/atelier-app/src/canvas.rs`, render active-scene placements in ascending z-order with per-map clipped grids (`World` gridless, `Zone` scaled/offset) and loading placeholders, and resolve token sizing, snapping, ruler measurement, and camera framing from topmost-map / union bounds.
- [x] 3.2 Implement GM-only double-click map selection (`selected_placement_id`, highlight frame, `Esc`/outside-click/token-click deselection), drag-to-move emitting `CanvasAction::PlacementMoved`, and `move_tokens_with_map` (default `false`, reset on deselect) translating contained pre-drag tokens and emitting `TokenMoved`; verify with `cargo test -p atelier-app canvas::tests`.

## 4. Scenes & Maps Popups, Selected-Map Menu, and Async Textures (`atelier-app/src/main.rs`)

- [x] 4.1 Update async map decoding/staging (`sync_active_map_textures`, `stage_ready_map_textures`) and P2P event handlers in `crates/atelier-app/src/main.rs` to decode/upload multiple active-scene textures concurrently, evict unused scene textures on switch, and handle `SceneUpdated`, `SceneDeleted`, `MapUpserted`, and `MapDeleted`.
- [x] 4.2 Add the `Scenes (M)` button beside `Maps (N)` in `Scene & Tokens`, implement `render_scenes_popup` (create, rename, switch, delete with confirmation; inspect/reorder/focus/remove active placements), update `render_maps_popup` as the Campaign Map Library with `Add to Scene` (and drag-drop auto-place), and add the floating GM selected-map menu (`Move tokens with map`, `Bring Forward`/`Send Back`, `Scale`, per-placement `Grid` calibration, `Remove from Scene`, `Done`).
- [x] 4.3 Update existing map/scene headless UI tests and add multi-map scene tests covering `Scenes` & `Maps` popups, double-click map move with `Move tokens with map` off vs on, layer order/scale/independent per-placement grid calibration/removal, and HUD non-overlap sweep with a selected placement active; verify `cargo test -p atelier-app`.

## 5. Full Verification

- [x] 5.1 Run `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, `cargo build --workspace`, and `openspec validate "multi-map-scenes" --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Archive the change with `openspec-archive-change` and sync main specs after implementation passes.
- Commit, push, and open a PR onto `main` closing GitHub issue #94.
