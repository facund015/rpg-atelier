# Implementation Tasks

- [x] **1. Storage Schema v8 & Token Floor (`atelier-core`)**
  - Add `MIN_TOKEN_SIZE = 0.05` and use it in `create_token` and `update_token`.
  - Add `camera_center_x`, `camera_center_y`, and `camera_zoom` (`Option<f32>`, `#[serde(default)]`) to `SceneRecord`.
  - Bump `SCHEMA_VERSION = 8`, implement `migrate_v7_to_v8`, load/save columns cleanly in `load_snapshot`/`update_scene`, and add `update_scene_camera`.
  - Add unit test covering `v7 -> v8` migration, camera persistence across reopen, and `0.05` token persistence.

- [x] **2. Networking Compatibility Check (`atelier-net`)**
  - Update `SceneRecord` struct literals in `crates/atelier-net/src/session.rs` tests with `None` camera fields.

- [x] **3. Canvas Rendering & Token Scaling (`atelier-app/src/canvas.rs`)**
  - Use `MIN_TOKEN_SIZE` (`0.05`) in `hit_test_filtered_tokens` and `draw_tokens`.
  - Update `SceneRecord` test literals in `canvas.rs` and add test for scaling/hitting `0.05` tokens on a `World` map.

- [x] **4. Camera Persistence, Restore & Inspector Scale (`atelier-app/src/main.rs`)**
  - Apply saved `SceneRecord` camera on campaign open (`apply_campaign_load_message`), scene switch (`select_active_scene`), and active deletion (`delete_scene`), defaulting to centered reset when unset.
  - Persist camera changes with idle debounce and immediate flush on scene switch, map add/replace, reset view, and `close_campaign` (without broadcasting camera changes to P2P clients).
  - Lower `Selected Token` `Size` `DragValue` minimum to `MIN_TOKEN_SIZE` (`0.05`) for `MapKind::World`.
  - Add UI/controller tests verifying map camera persistence/restore across reopen and scene switch, and `World` token scaling down to `0.05`.
