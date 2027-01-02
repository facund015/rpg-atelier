# Spec Delta

## ADDED Requirements

### Requirement: Persist per-scene AoE templates and freehand drawings across schema v18 migration
The system SHALL persist per-scene AoE templates and freehand drawings (next ID, sanitized templates, and sanitized strokes) in SQLite schema v18 (`scenes.overlays_json`) with `update_scene_overlays`, enforcing finite geometry, hex colors, stroke decimation, and bounds (`128` templates, `512` drawings, `1024` points per stroke). Opening v1–v17 databases SHALL migrate cleanly to v18 with empty overlays.

#### Scenario: Persisting and sanitizing templates and drawings across reopen
- **WHEN** a campaign saves `Circle`, `Cone`, `Line`, and `Square` templates plus freehand strokes (including non-finite points, invalid colors, or oversized counts/widths), closes, and reopens
- **THEN** storage sanitizes coordinates, clamps stroke widths and bounds, normalizes colors, and restores all valid templates and drawings with their `owner_peer_id` and `next_id` intact

#### Scenario: Migrating a schema v17 campaign database to schema v18
- **WHEN** an existing schema version 17 campaign database containing scenes, maps, fog, tokens, actors, logs, and Co-GMs is opened
- **THEN** the database upgrades cleanly to schema version 18, initializes `overlays_json` to empty overlays on every scene, and preserves all existing campaign rows intact
