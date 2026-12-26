# Spec Delta

## ADDED Requirements

### Requirement: Persist multi-map scenes and campaign map library across schema v15 migration
The system SHALL persist normalized `maps`, `scenes`, and `scene_maps` tables in SQLite schema v15, with independent per-placement grid calibration seeded from `MapRecord` defaults when placed. Opening schema v1–v14 databases (and earlier 7-column v15 `scene_maps` tables) SHALL migrate automatically without data loss or legacy single-map compatibility modes.

#### Scenario: Migrating a schema v14 single-map campaign to schema v15
- **WHEN** a schema v14 campaign containing a gridded map scene (with image asset, tokens, and saved camera) and an empty scene without an image is opened
- **THEN** the database upgrades to schema v15, converts the imaged scene into a `maps` entry plus a `(0, 0)` `scene_maps` placement at scale `1.0` with its migrated grid settings, leaves the blank scene with zero placements, and preserves all scene IDs, tokens, actors, logs, and camera positions

#### Scenario: Creating named multi-map scenes, placing independent map copies, and removing placements vs deleting maps
- **WHEN** a GM creates scenes such as `Tavern Hall` and `Lower Vault`, places the same map twice in `Tavern Hall` and once in `Lower Vault`, updates grid settings on one placed copy, removes that placement from `Tavern Hall`, and later deletes the map from the library
- **THEN** the grid calibration update applies only to the edited placement while sibling copies and the library `MapRecord` keep their defaults, removing the placement keeps the map in the library and in `Lower Vault`, and deleting the map removes its remaining placements while keeping both scenes and all tokens intact
