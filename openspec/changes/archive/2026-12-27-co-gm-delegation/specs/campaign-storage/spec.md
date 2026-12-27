# Spec Delta

## ADDED Requirements

### Requirement: Persist delegated Co-GM peer IDs across schema v16 migration
The system SHALL persist Host-granted Co-GM peer IDs, last-known nicknames, and grant timestamps in SQLite schema v16 (`co_gms`). `CampaignStore` SHALL expose `grant_co_gm`, `revoke_co_gm`, and `list_co_gms`, reject blank or `"gm"` peer IDs, and migrate schema v1–v15 databases cleanly to v16 with zero initial Co-GMs.

#### Scenario: Granting, persisting, revoking Co-GMs, and rejecting invalid IDs
- **WHEN** the Host calls `grant_co_gm` for peer `peer-kestrel`, reopens the campaign database, attempts to grant `""` or `"gm"`, and later calls `revoke_co_gm` for `peer-kestrel`
- **THEN** the reopened database preserves `peer-kestrel` in `list_co_gms`, invalid IDs return validation errors without modifying `co_gms`, and revoking removes `peer-kestrel` permanently across reopen

#### Scenario: Migrating a schema v15 campaign database to schema v16
- **WHEN** an existing schema version 15 campaign database containing scenes, maps, tokens, actors, and logs is opened
- **THEN** the database upgrades cleanly to schema version 16 with an empty `co_gms` table and preserves all existing campaign rows intact
