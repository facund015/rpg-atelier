# offline-character-vault Specification

## Purpose
Provides profile-scoped, cloudless local storage for standalone offline TTRPG characters and persistent bidirectional links to campaign actors across system packs and editions.

## Requirements

### Requirement: Persist standalone offline characters scoped per local user profile
The system SHALL store standalone offline characters locally per active user profile (without cloud storage), preserving each character's unique ID, name, `system_id`, resolved pack setup selection and manifest JSON, sheet payload JSON, attached compendium entry snapshots, local revision counter, and timestamps across restarts.

#### Scenario: Creating, editing, and reopening a standalone offline character
- **WHEN** a player selects a system pack and setup preset (such as `D&D 5e (2014)`), creates a standalone character offline, edits sheet fields or applies loaded compendium entries, and restarts the application
- **THEN** the character persists under that user profile with its assembled manifest, updated sheet values, and evaluated derived stats without requiring any campaign database or live lobby connection

### Requirement: Maintain persistent links between vault characters and campaign actors
The system SHALL persist a bidirectional link record (`local_character_id` <-> `(lobby_id, actor_id, last_synced_rev, last_synced_sheet_json)`) on a local vault character, enforcing matching `system_id` and compatible edition before binding and tracking whether local changes are dirty relative to `last_synced_rev`.

#### Scenario: Rejecting cross-system binding and tracking dirty state on a linked character
- **WHEN** a user attempts to link a `"cortex"` vault character to a `"dnd5e"` campaign actor, OR edits a validly linked `"dnd5e"` vault character while offline
- **THEN** the cross-system link is rejected with a clear mismatch error, while valid offline edits increment local dirty state while retaining `last_synced_rev` and `last_synced_sheet_json` for subsequent three-way sync
