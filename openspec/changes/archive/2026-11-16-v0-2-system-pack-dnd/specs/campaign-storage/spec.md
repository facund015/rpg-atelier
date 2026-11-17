# Spec Delta

## ADDED Requirements

### Requirement: Persist campaign system pack selection and character actor sheets across v4 migration
The system SHALL persist each campaign's `system_id`, generic JSON character actor sheets (identifier, name, optional `owner_peer_id`, dynamic sheet data map, timestamps), and optional `actor_id` references on tokens, and SHALL migrate existing schema version 1, 2, and 3 databases cleanly to schema version 4.

#### Scenario: Migrating an existing v3 campaign and persisting linked actors
- **WHEN** a schema version 3 campaign is opened, an actor is created and assigned to a persistent player `PeerInfo.id`, and a token is linked to that actor
- **THEN** the database upgrades cleanly to schema version 4 without losing existing rows, and reopening the campaign preserves the `system_id`, actor sheet values, owner peer assignment, and token `actor_id` link
