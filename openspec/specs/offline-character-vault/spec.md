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

### Requirement: Persist optional D&D Beyond source link and local portrait on vault characters
The Offline Character Vault SHALL persist optional `dndbeyond_source` metadata (`character_id`, `campaign_id`, `avatar_url`, `last_synced_at`, `sync_outbound`, `sync_inbound`) and content-addressed `portrait_asset_hash` (with image bytes under `<vault_dir>/portraits/`) on `LocalCharacter`, clear `dndbeyond_source` on `duplicate`, disable sync flags on `copy_to_profile`, and apply in-place D&D Beyond updates without breaking campaign links.

#### Scenario: Persisting D&D Beyond source metadata and handling duplicate and cross-profile copy
- **WHEN** a vault character with `dndbeyond_source` and `portrait_asset_hash` is saved and reloaded, then duplicated and copied to another profile
- **THEN** both fields round-trip cleanly from `character_vault.json` (and legacy JSON without them still loads), `duplicate` clears `dndbeyond_source` while sharing `portrait_asset_hash`, and `copy_to_profile` keeps source metadata with `sync_outbound` and `sync_inbound` reset to `false`

#### Scenario: Automatically applying a vault character portrait when spawning a linked token as GM
- **WHEN** a GM spawns a token for a campaign actor linked to a local vault character whose `portrait_asset_hash` exists in `<vault_dir>/portraits/`
- **THEN** the spawned token receives that normalized portrait asset hash stored in the campaign database (and published when hosting) without overwriting custom images on already-customized tokens

### Requirement: Share unified character header, identity, and sheet rendering between Vault and Campaign views
The Character Vault editor and the Campaign Characters tab SHALL render through the same shared top header card (portrait, editable name, system/edition/DDB badge, and `"dnd5e"` identity plus multiline notes) and the same shared sheet body (checks, rests, actions and features, spellcasting, defenses, inventory, and pack sections). View-specific differences SHALL be limited to explicit campaign-only or vault-only controls.

#### Scenario: Viewing matching header, portrait, and sheet body across Vault and Campaign
- **WHEN** a `"dnd5e"` character linked to a local Vault record with a portrait opens in both the Character Vault editor and the Campaign Characters tab
- **THEN** both views render the same full-width top header card (including the 36x36 portrait, editable name, system/edition/DDB badge, and embedded identity and notes controls) and the same balanced two-column sheet body, while hiding campaign-only target, contest, coin-grant, transfer, and GM metadata controls inside the standalone Vault
