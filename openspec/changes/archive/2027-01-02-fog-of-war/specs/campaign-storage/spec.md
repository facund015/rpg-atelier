# Spec Delta

## ADDED Requirements

### Requirement: Persist per-scene Fog of War state across schema v17 migration
The system SHALL persist each scene's `SceneFogOfWar` JSON (`enabled`, `default_hidden`, and sanitized ordered `Rect`, `Polygon`, and `Brush` ops) in SQLite schema v17 (`scenes.fog_json`) with `CampaignStore::update_scene_fog`. Opening schema v1–v16 databases SHALL migrate cleanly to v17 with fog disabled by default and existing campaign data intact.

#### Scenario: Persisting and sanitizing fog geometry across campaign reopen
- **WHEN** a GM enables Fog of War on a scene such as `Sun Vault`, records `Rect`, `Polygon`, and `Brush` ops (including malformed non-finite coordinates or out-of-range radii), closes the campaign, and reopens it
- **THEN** storage sanitizes invalid coordinates/radii and enforces op/point bounds, and reopening restores the exact sanitized `enabled`, `default_hidden`, and ordered `ops` sequence on `Sun Vault`

#### Scenario: Migrating a schema v16 campaign database to schema v17
- **WHEN** an existing schema version 16 campaign database containing scenes, maps, tokens, actors, logs, and Co-GMs is opened
- **THEN** the database upgrades cleanly to schema version 17, initializes `fog_json` so every existing scene has fog disabled (`enabled: false`), and preserves all existing campaign rows intact
