## ADDED Requirements

### Requirement: Persist multiple typed campaign maps and active map selection across schema v7
The system SHALL store multiple `SceneRecord` maps per campaign with `map_kind` (`world` gridless or `zone` gridded), track `active_scene_id` in `campaigns`, clone imported map image files into the campaign's managed `<campaign>_maps` directory so deleting originals never breaks maps, support creating, renaming, switching, and deleting maps, and migrate schema v1–v6 databases to v7.

#### Scenario: Creating, switching, and deleting World and Zone maps across reopen and v6 migration
- **WHEN** a GM opens a schema v6 campaign, creates a gridless `World` map and a gridded `Zone` map with tokens (deleting the original source files afterward), switches the active map, renames one, deletes another, and reopens the database
- **THEN** the database upgrades cleanly to schema v7, cloned image files persist inside `<campaign>_maps`, and reopening restores all remaining maps, `map_kind` grid constraints, per-map tokens, and `active_scene_id`
