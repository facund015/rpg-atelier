## ADDED Requirements

### Requirement: Persist and restore per-map camera viewport across schema v8
The system SHALL store optional `camera_center_x`, `camera_center_y`, and `camera_zoom` values on each `SceneRecord` in SQLite (`scenes`), provide `update_scene_camera`, preserve `NULL` camera columns for unpositioned scenes, and migrate schema v1–v7 databases cleanly to schema v8.

#### Scenario: Persisting and migrating map viewport state to schema v8
- **WHEN** a schema v7 campaign database is opened, a map scene's camera center and zoom are updated via `update_scene_camera`, and the campaign is reopened
- **THEN** the database upgrades cleanly to schema v8, unedited migrated scenes retain `None` camera fields, and the edited scene restores its exact saved center and zoom

## MODIFIED Requirements

### Requirement: Persist token creation, updates, movement, and deletion
The system SHALL create, update, move, and delete token records in local storage, clamping token `size` at `MIN_TOKEN_SIZE` (`0.05`) so small world-map markers and combat tokens alike survive application restarts.

#### Scenario: Persisting token lifecycle across reopen
- **WHEN** a token is created or updated with size `0.05`, moved to new coordinates, renamed, and another token is deleted before closing and reopening the campaign
- **THEN** the reopened campaign preserves the token at its `0.05` size and updated coordinates without the deleted token
