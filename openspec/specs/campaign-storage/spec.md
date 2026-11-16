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
