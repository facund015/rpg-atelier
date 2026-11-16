# Spec Delta

## ADDED Requirements

### Requirement: Persist a campaign host key and migrate v2 databases to v3
The system SHALL generate and persist a 32-byte host secret key for each campaign and automatically upgrade schema version 1 and 2 databases to schema version 3 without losing existing campaign data.

#### Scenario: Creating a campaign generates a persistent host key
- **WHEN** the user creates a new campaign database
- **THEN** the system stores a valid 32-byte host secret key on the campaign record and preserves the exact same key when reopened

#### Scenario: Opening a schema v2 campaign database
- **WHEN** the user opens a campaign database created with schema version 2
- **THEN** the system upgrades the schema to version 3, generates a host secret key for the campaign, and preserves all existing scenes, assets, tokens, and log entries
