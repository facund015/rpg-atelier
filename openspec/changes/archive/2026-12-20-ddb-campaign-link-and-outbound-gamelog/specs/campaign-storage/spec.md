## ADDED Requirements

### Requirement: Persist optional D&D Beyond campaign link across schema v14 migration
The system SHALL store an optional positive D&D Beyond campaign ID on the local campaign database (`campaigns.ddb_campaign_id`) and expose it on campaign metadata across schema version 14. Opening schema v1–v13 databases SHALL migrate cleanly to v14 with no linked campaign and no data loss. Linking or unlinking SHALL validate that any supplied ID is positive and representable as a signed 64-bit integer.

#### Scenario: Linking, unlinking, and reopening a campaign persists the D&D Beyond campaign ID
- **WHEN** a user links a campaign to ID `884201`, closes and reopens the database, then unlinks the campaign and reopens again
- **THEN** the first reopen restores `ddb_campaign_id = Some(884201)`, the second reopen restores `None`, and attempting to persist `0` returns a validation error without modifying stored state

#### Scenario: Migrating a schema v13 campaign database to schema v14
- **WHEN** a campaign database created with schema version 13 containing scenes, tokens, actors, and log entries is opened
- **THEN** the database upgrades cleanly to schema version 14, sets `ddb_campaign_id` to `None`, and preserves all existing campaign rows intact
