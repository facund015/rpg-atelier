# campaign-storage Specification

## Purpose

Provides local, cloudless campaign file creation, opening, schema initialization, and durable persistence of scenes, tokens, and session log entries on the host machine.

## Requirements

### Requirement: Create a new local campaign database
The system SHALL create a new campaign database file at a user-chosen path with an initialized schema and campaign metadata.

#### Scenario: Creating a campaign at a new path
- **WHEN** the user creates a campaign with a non-empty name and valid target file path
- **THEN** the system initializes the local database tables and stores the campaign identifier, name, and creation timestamp

#### Scenario: Rejecting an empty campaign name
- **WHEN** the user attempts to create a campaign with a blank name
- **THEN** the system rejects the operation with a validation error and does not create a campaign record

### Requirement: Open an existing local campaign database
The system SHALL open an existing campaign database file, validate its schema version, and load the campaign metadata and active scene state.

#### Scenario: Opening a valid campaign file
- **WHEN** the user opens a previously created campaign database file
- **THEN** the system loads the stored campaign metadata, scenes, tokens, and recent log entries

#### Scenario: Opening a corrupt or incompatible file
- **WHEN** the user opens a file that is not a valid campaign database
- **THEN** the system returns a clear storage error without modifying the file

### Requirement: Persist scenes, tokens, and session log entries locally
The system SHALL persist created scenes, token records, and dice or chat log entries so they survive application restarts without any cloud connection.

#### Scenario: Persisting log entries across reopen
- **WHEN** a dice roll or chat entry is recorded in an open campaign and the campaign is closed and reopened
- **THEN** the recorded entry is present in the loaded session log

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
