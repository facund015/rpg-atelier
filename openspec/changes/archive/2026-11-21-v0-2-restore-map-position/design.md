# Design: Map Camera Persistence and World Token Scale

## Per-Scene Camera State (`SCHEMA_VERSION = 8`)
- Add `camera_center_x: Option<f32>`, `camera_center_y: Option<f32>`, and `camera_zoom: Option<f32>` to `SceneRecord` with `#[serde(default)]` for backwards-compatible snapshot deserialization.
- Migrate `scenes` in `migrate_v7_to_v8` by checking `PRAGMA table_info(scenes)` before executing `ALTER TABLE scenes ADD COLUMN ... REAL`.
- Add `CampaignStore::update_scene_camera(scene_id, center_x, center_y, zoom)` to write camera state directly without overwriting unrelated fields or triggering `scenes` name validation.

## Viewport Debounce & Restore (`AtelierApp`)
- Store `camera_dirty_since: Option<f64>` (tracked via egui `input.time`) and helper `apply_scene_camera(scene, image_dims)` / `flush_active_scene_camera()`.
- On campaign open (`apply_campaign_load_message`), map texture upload (`sync_active_map_texture`), scene switch (`select_active_scene`), and active scene deletion (`delete_scene`):
  - If the newly active `SceneRecord` has `Some((cx, cy, zoom))` (finite numbers), apply them directly to `self.canvas.camera`.
  - Otherwise (`None`), center with `self.canvas.camera.reset(image_dims)`.
- During each frame in `render_ui`: compare `self.canvas.camera` to `snap.active_scene()` (`camera_center_x/y/zoom`). When changed on a GM host campaign:
  - Update the active `SceneRecord` in memory immediately and set `camera_dirty_since` if `None`.
  - Flush to SQLite once `!pointer_down && time - dirty_since >= 0.35`, and ALWAYS flush immediately inside `select_active_scene`, `delete_scene`, `add_map_bytes`, `Reset View`, and `close_campaign`.
- Do NOT emit `HostCommand::PublishMapAndSyncScene` on camera movement so remote players maintain independent viewports.

## World Token Minimum Size
- Export `pub const MIN_TOKEN_SIZE: f32 = 0.05` in `atelier_core::campaign`.
- Clamp storage (`create_token`, `update_token`) and `canvas.rs` (`hit_test_filtered_tokens`, `draw_tokens`) using `MIN_TOKEN_SIZE`.
- In `main.rs` inspector, bind `DragValue` minimum to `MIN_TOKEN_SIZE` (`speed(0.02)`) when the active scene is `MapKind::World`, keeping `0.5` (`speed(0.1)`) for `Zone` maps.
