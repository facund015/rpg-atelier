# Spec Delta

## ADDED Requirements

### Requirement: Migrate existing v1 campaign databases safely
The system SHALL automatically migrate schema version 1 campaign databases to schema version 2 upon opening without losing existing campaign metadata, scenes, tokens, or log entries.

#### Scenario: Opening a schema v1 campaign database
- **WHEN** the user opens a campaign database created with schema version 1
- **THEN** the system upgrades the schema to version 2, preserves all existing rows, and applies default grid and asset columns

### Requirement: Persist content-addressed map assets locally
The system SHALL store imported map asset bytes keyed by content hash so duplicate assets are deduplicated locally and scenes reference their active map by hash.

#### Scenario: Importing identical map images twice
- **WHEN** the same image bytes are stored twice in the local campaign database
- **THEN** only one asset record is stored under that content hash and the active scene references it cleanly

### Requirement: Persist scene grid configuration and map reference
The system SHALL update and persist a scene's grid mode (`square`, `hex`, or `none`), cell size, grid offsets, scale unit settings, and map asset hash across restarts.

#### Scenario: Reopening after editing scene grid and map
- **WHEN** the user attaches a map image and updates grid settings on a scene, then closes and reopens the campaign
- **THEN** the reopened scene restores the attached map asset reference and all grid configuration values

### Requirement: Persist token creation, updates, movement, and deletion
The system SHALL create, update, move, and delete token records in local storage so all token changes survive application restarts.

#### Scenario: Persisting token lifecycle across reopen
- **WHEN** a token is created, moved to new coordinates, renamed or resized, and a second token is deleted before closing and reopening the campaign
- **THEN** the reopened campaign contains the first token at its updated position and attributes, and does not contain the deleted token
