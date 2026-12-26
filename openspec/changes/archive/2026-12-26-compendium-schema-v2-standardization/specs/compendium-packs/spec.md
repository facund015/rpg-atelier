# Spec Delta

## REMOVED Requirements

### Requirement: Document optional structured payload schemas in compendium-pack.schema.json
**Reason**: Replaced by the breaking `schema_version: 2` canonical contract matching D&D Beyond sheet fields and character-derived snapshots.
**Migration**: Re-import upgraded `schema_version: 2` packs from `rpg-atelier-source/packs` (matching `pack_id` replaces old packs cleanly); already-saved campaign SQLite snapshots remain readable in previews.

## ADDED Requirements

### Requirement: Enforce schema_version 2 canonical payload schemas in compendium-pack.schema.json
`schemas/compendium-pack.schema.json` SHALL require `schema_version: 2` and define canonical v2 `$defs` for structured payloads (`spell_level`, `activation`, `range`, `uses_max`, `recharge`, `upcast_scaling`, `upcast_note`, canonical `attack_type`/`save_ability`/`weapon_properties`, symbolic formula tokens, and `"actions"` category). The loader SHALL reject `schema_version: 1` manifests and deprecated legacy keys with actionable validation errors.

#### Scenario: Loading a valid schema_version 2 structured compendium pack
- **WHEN** a folder or `.zip` pack declares `schema_version: 2` with canonical v2 fields (`spell_level`, `activation`, `range`, `uses_max`, `recharge`, `upcast_scaling`, `upcast_note`, and `"actions"` entries)
- **THEN** validation succeeds and indexes every entry cleanly with zero errors

#### Scenario: Rejecting a legacy schema_version 1 pack or deprecated keys
- **WHEN** a pack declares `schema_version: 1` or uses deprecated v1 keys (`level` on spells, `casting_time`, `higher_levels`, `reach_or_range`, or `uses` on action entries)
- **THEN** the loader rejects the pack with an actionable error naming the manifest or offending entry key without crashing or corrupting installed packs
