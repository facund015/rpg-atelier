# Proposal: Restore Saved Map Camera Position and World Token Scaling

## Why
1. Reopening a campaign or switching between campaign maps resets `Camera2D` to the default centered `1.0x` view, forcing the GM to re-pan and re-zoom every time they resume a session (`#41`).
2. Tokens placed on large gridless World maps cannot currently scale below `0.5` in the inspector (`0.25` in storage/canvas), making pins and party markers disproportionately large at regional scale (`#45`).

## What Changes
- **Schema v8 (`atelier-core`)**: Add nullable `camera_center_x`, `camera_center_y`, and `camera_zoom` columns to `scenes` (`SceneRecord`) with automatic `v7 -> v8` migration and `CampaignStore::update_scene_camera`.
- **Viewport persistence & restore (`atelier-app`)**: Persist the active map's pan/zoom (`Camera2D`) with debounce on idle and flush immediately on scene switch, map removal, reset view, and campaign close; restore each map's saved camera position when reopening a campaign or switching scenes (without syncing GM camera movement to remote players).
- **World-map token minimum scale (`atelier-core`, `atelier-app`)**: Lower `MIN_TOKEN_SIZE` to `0.05` in storage and canvas rendering/hit-testing, and allow `World` map tokens in the inspector to scale down to `0.05` while keeping `Zone` grid token inspector range at `0.5..=4.0`.

## Scope & Impact
- Local SQLite schema bumps cleanly from v7 to v8 (`migrate_v7_to_v8`); existing campaigns open cleanly with `NULL` camera columns falling back to default centered framing until moved.
- Does not change P2P protocol camera sync: remote players keep independent cameras.
