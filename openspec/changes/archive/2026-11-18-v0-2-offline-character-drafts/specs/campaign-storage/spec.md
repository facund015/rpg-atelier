## ADDED Requirements

### Requirement: Track monotonic actor revisions across schema v6 migration
The system SHALL store a monotonic integer `rev` (defaulting to `1`) on every actor record, increment `rev` atomically on every actor update, and migrate schema v1–v5 databases to schema v6 while preserving all existing actor records.

#### Scenario: Incrementing actor revision on sheet updates and migrating v5 databases to v6
- **WHEN** a schema version 5 campaign database with saved actors is opened and an existing actor sheet is updated
- **THEN** the database upgrades cleanly to schema version 6 with `rev = 1` on migrated rows, and each subsequent `update_actor` call increments the returned and persisted `rev` monotonically
