## ADDED Requirements

### Requirement: Persist optional D&D Beyond source link and local portrait on vault characters
The Offline Character Vault SHALL persist optional `dndbeyond_source` metadata (`character_id`, `campaign_id`, `avatar_url`, `last_synced_at`, `sync_outbound`, `sync_inbound`) and content-addressed `portrait_asset_hash` (with image bytes under `<vault_dir>/portraits/`) on `LocalCharacter`, clear `dndbeyond_source` on `duplicate`, disable sync flags on `copy_to_profile`, and apply in-place D&D Beyond updates without breaking campaign links.

#### Scenario: Persisting D&D Beyond source metadata and handling duplicate and cross-profile copy
- **WHEN** a vault character with `dndbeyond_source` and `portrait_asset_hash` is saved and reloaded, then duplicated and copied to another profile
- **THEN** both fields round-trip cleanly from `character_vault.json` (and legacy JSON without them still loads), `duplicate` clears `dndbeyond_source` while sharing `portrait_asset_hash`, and `copy_to_profile` keeps source metadata with `sync_outbound` and `sync_inbound` reset to `false`

#### Scenario: Automatically applying a vault character portrait when spawning a linked token as GM
- **WHEN** a GM spawns a token for a campaign actor linked to a local vault character whose `portrait_asset_hash` exists in `<vault_dir>/portraits/`
- **THEN** the spawned token receives that normalized portrait asset hash stored in the campaign database (and published when hosting) without overwriting custom images on already-customized tokens
