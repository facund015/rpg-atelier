## MODIFIED Requirements

### Requirement: Create a new local campaign database
The system SHALL create a new campaign database file at a user-chosen path only when supplied with a non-empty campaign name and a valid registered system pack identifier, formatting its initial schema metadata, `system_config`, default scene settings, and typed `<system_id>_sheets` table strictly from the chosen system pack.

#### Scenario: Creating a campaign at a new path
- **WHEN** the user creates a campaign with a non-empty name, valid target file path, and `system_id = "dnd5e"`
- **THEN** the system initializes the local database tables, stores `"dnd5e"` metadata and `system_config`, initializes the default scene from the `"dnd5e"` pack defaults (`square`, `5.0 ft`), and creates a typed `dnd5e_sheets` SQLite table

#### Scenario: Creating a campaign with a non-default system pack
- **WHEN** the user creates a campaign specifying `system_id = "cortex"`
- **THEN** the system stores `"cortex"` metadata and `system_config`, formats default scene settings from the `"cortex"` pack (`none`, `1.0 zone`), creates a typed `cortex_sheets` table matching `"cortex"` fields, and preserves that formatting when reopened

#### Scenario: Rejecting an empty campaign name
- **WHEN** the user attempts to create a campaign with a blank name
- **THEN** the system rejects the operation with a validation error and does not create a campaign record

#### Scenario: Rejecting a missing or unknown system pack
- **WHEN** the user attempts to create a campaign with a blank or unknown `system_id`
- **THEN** the system rejects the operation with a validation or unknown-system error and does not create a campaign record

## ADDED Requirements

### Requirement: Format and synchronize system-typed actor tables across schema v5 migration
The system SHALL maintain a sanitized `<system_id>_sheets` SQLite table whose `INTEGER` and `TEXT` columns match the chosen pack's schema alongside `actors.sheet_json`, and SHALL migrate existing schema v1–v4 campaign databases cleanly to schema v5 while preserving existing `system_id`, campaign rows, and actor sheet values.

#### Scenario: Migrating an existing v4 campaign database to v5
- **WHEN** an existing schema version 4 campaign (`system_id = "dnd5e"`) with saved actors is opened
- **THEN** the database upgrades cleanly to schema version 5, creates `system_config` and `dnd5e_sheets`, and backfills all existing actors into `dnd5e_sheets` without data loss
