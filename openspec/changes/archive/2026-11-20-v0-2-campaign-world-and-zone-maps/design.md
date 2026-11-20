# Design: Campaign World and Zone Maps

## Context

Campaign SQLite storage already models a one-to-many `scenes` table and links `tokens.scene_id` to a scene, yet the application hardcoded `.scenes.first()` everywhere. Introducing multiple maps of two distinct types (`World` vs. `Zone`) builds cleanly on `SceneRecord` and `TokenRecord` without altering peer-to-peer blob transfer semantics.

## Decisions

### 1. Map Types (`MapKind`) and Grid Invariants
- `MapKind::World` (`"world"`): Represents high-level geography (continents, provinces, settlements). `grid_kind` is forced to `GridKind::None` on write and read, and `draw_grid`, `snap_ruler_world`, and `finish_token_grab` treat `MapKind::World` as gridless.
- `MapKind::Zone` (`"zone"`): Represents tactical/combat locations with `GridKind::Square` or `GridKind::Hex`. If a campaign pack defaults to `GridKind::None`, newly created `MapKind::Zone` scenes default to `GridKind::Square` (and `update_scene` normalizes `GridKind::None` to `GridKind::Square` for `Zone` maps).
- Existing initial `'Default Scene'` on campaign creation derives its `map_kind` from the system pack's `scene_defaults.grid_kind` (`"world"` if `"none"`, `"zone"` otherwise), preserving existing system-pack defaults.

### 2. SQLite Schema v7 & Active Scene Persistence
- Add `scenes.map_kind TEXT NOT NULL DEFAULT 'zone'` and `campaigns.active_scene_id INTEGER`.
- `migrate_v6_to_v7` inspects `PRAGMA table_info` before altering `scenes` and `campaigns`, marks legacy scenes with `grid_kind = 'none'` as `'world'`, and sets `campaigns.active_scene_id` to the first scene row ID.
- `CampaignStore::create_scene`, `set_active_scene`, and `delete_scene` maintain valid state invariants (rejecting blank names and preventing deletion of the sole remaining scene).

### 3. Compressed Preview Thumbnails & Texture Lifetime
- `decode_map_thumbnail` decodes image bytes and downscales using `image::DynamicImage::thumbnail(160, 160)` before uploading to `egui` textures stored in `CanvasState::map_thumbnails`.
- Keeping `map_thumbnails` inside `CanvasState` ensures thumbnail textures follow the existing pre-paint `TextureHandle` teardown lifecycle when closing a campaign or leaving a lobby, rather than dropping GPU textures mid-frame.

### 4. P2P Active Scene Synchronization
- Host `PublishMapAndSyncScene` and `ServerBroadcast::SceneUpdated` update `HostShared.snapshot.active_scene_id`, upsert the scene record, and update `HostShared.active_asset` (clearing it when switching to a map with no image). Clients receiving `SceneUpdated` set `active_scene_id` and prune incompatible token selections.
