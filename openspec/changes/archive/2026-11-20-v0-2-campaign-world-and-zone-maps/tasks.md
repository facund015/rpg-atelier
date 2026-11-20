## 1. Core Storage & Schema v7 (`atelier-core`)

- [x] 1.1 Add `MapKind` (`World` | `Zone`) to `crates/atelier-core/src/grid.rs`.
- [x] 1.2 Add `SceneRecord.map_kind`, `CampaignSnapshot.active_scene_id`, `active_scene()`/`active_scene_mut()`, schema v7 creation and `migrate_v6_to_v7`, and `create_scene`/`set_active_scene`/`delete_scene` in `crates/atelier-core/src/campaign.rs`.
- [x] 1.3 Add core persistence and v6->v7 migration unit tests in `crates/atelier-core/src/campaign.rs`.

## 2. P2P Active Scene Synchronization (`atelier-net`)

- [x] 2.1 Update `run_host` in `crates/atelier-net/src/session.rs` to sync `active_scene_id` and `active_asset` across `PublishMapAndSyncScene` and `ServerBroadcast::SceneUpdated`, and update network test fixtures.

## 3. Compressed Thumbnails, Per-Scene Filtering & Maps Popup (`atelier-app`)

- [x] 3.1 Add `MAP_THUMBNAIL_MAX_DIMENSION`, `decode_map_thumbnail`, `CanvasState::map_thumbnails`, `upload_decoded_thumbnail`, per-scene token filtering (`hit_test_scene_token`), and `MapKind::World` gridless enforcement in `crates/atelier-app/src/canvas.rs`.
- [x] 3.2 Update `crates/atelier-app/src/main.rs` to decode thumbnails off the UI thread on campaign open, manage multiple maps (`add_map_*`, `select_active_scene`, `rename_scene`, `delete_scene`, `ensure_map_thumbnail`), route active scene references via `active_scene()`, replace the inline Play `Map` input with the `Maps (<count>)` trigger, and implement `render_maps_popup`.
- [x] 3.3 Add UI/integration test `campaign_maps_popup_adds_previews_switches_and_deletes_world_and_zone_maps` in `crates/atelier-app/src/main.rs`.

## 4. Verification & Spec Sync

- [x] 4.1 Validate OpenSpec change strictly, sync delta specs to main `openspec/specs/`, and verify `cargo clippy` and `cargo test`.
