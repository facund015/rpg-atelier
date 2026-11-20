# Change: Campaign World and Zone Maps with Compressed Preview Popup

## Why

A campaign currently stores and edits only a single active scene inline in the `Play` tab. Game Masters need to add multiple maps per campaign—categorized into gridless **World Maps** (continents, regions, towns) and gridded **Zone Maps** (tactical combat encounters)—and switch between them quickly via a visual preview popup without losing per-map tokens or grid calibration.

## What Changes

- **Core Data Model & Storage (`atelier-core`)**:
  - Add `MapKind` (`World` | `Zone`) to `grid.rs` and `SceneRecord.map_kind` plus `CampaignSnapshot.active_scene_id` with helper accessors `active_scene()` / `active_scene_mut()`.
  - Upgrade SQLite schema to v7 (`migrate_v6_to_v7`), persisting `scenes.map_kind` and `campaigns.active_scene_id`, alongside `CampaignStore::create_scene`, `set_active_scene`, and `delete_scene`.
- **P2P Sync (`atelier-net`)**:
  - Update host state handling for `PublishMapAndSyncScene` and `ServerBroadcast::SceneUpdated` so switching or adding maps updates `active_scene_id` and syncs the displayed scene and asset across connected peers.
- **Desktop Shell & Canvas (`atelier-app`)**:
  - Add `MAP_THUMBNAIL_MAX_DIMENSION` (`160`), `decode_map_thumbnail`, `CanvasState::map_thumbnails`, per-scene token filtering (`hit_test_scene_token` and `draw_tokens`), and gridless enforcement when `map_kind == MapKind::World`.
  - Replace the inline `Map` path row in the `Play` tab (`render_scene_controls`) with a `Maps (<count>)` button that opens the `Campaign Maps` popup (`render_maps_popup`), supporting adding typed maps, browsing compressed thumbnail previews grouped into World vs. Zone sections, renaming, displaying, and deleting maps.

## Impact

- `crates/atelier-core/src/grid.rs`
- `crates/atelier-core/src/campaign.rs`
- `crates/atelier-net/src/session.rs`
- `crates/atelier-app/src/canvas.rs`
- `crates/atelier-app/src/main.rs`
- `openspec/specs/campaign-storage/spec.md`
- `openspec/specs/desktop-shell/spec.md`
