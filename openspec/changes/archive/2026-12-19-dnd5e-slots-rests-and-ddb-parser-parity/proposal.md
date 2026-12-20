# Proposal

## Why

The built-in `"dnd5e"` system pack lacks spell slot tracking (levels 1–9), Pact Magic slots, and short/long rest actions, which blocks both full tabletop play and Phase 3 outbound D&D Beyond write-backs (`PUT /spell/slots`, `PUT /spell/pact-magic`, and `PUT /action/limited-use`). At the same time, `SheetAction` lacks external D&D Beyond action references and spell metadata, and the raw `character-service/v5` parser still has parity gaps including misclassifying non-legacy 2014 supplements as 2024, omitting `spellcasting_ability`, ignoring `statId`-backed modifiers, missing extended `characterValues` overrides, and lacking optional enrichment from loaded local compendium packs.

## What Changes

- Add declarative spell slots (`spell_slot_1_used`/`max` through `spell_slot_9_used`/`max`), Pact Magic slots (`pact_slot_level`, `pact_slot_used`, `pact_slot_max`), and derived `spell_slots_summary` to the built-in `"dnd5e"` pack (`crates/atelier-core/src/packs/dnd5e.json` and `dnd5e.rhai`), automatically upgrading existing campaigns and vault characters through the existing built-in refresh hooks.
- Add optional `ExternalActionRef { id: i64, entity_type_id: i64 }`, optional spell metadata (`spell_level`, `prepared`, `ritual`, `concentration`), and `apply_dnd5e_rest(sheet_json, RestKind, edition)` supporting short and long rests to `crates/atelier-core/src/combat.rs`.
- Close raw `character-service/v5` parser gaps in `crates/atelier-core/src/importers/dndbeyond.rs`: fix `definition_is_2024` (stop treating `isLegacy == Some(false)` as 2024), populate `spellcasting_ability` and spell/pact slots, preserve clamped slot usage across `merge_dndbeyond_update` and `set_imported_character_edition`, extract spell metadata, per-spell/item `limitedUse`, `external_ref`, `resetType` `4` (`"None"`), `statId`-backed modifiers, and extended `characterValues` overrides (action `maxUses`/`resetType`, weapon to-hit/damage bonuses, saves, skills, initiative, and speed).
- Add optional `enrich_character_from_compendium` in `atelier-core` to fill missing descriptions or structured action fields from loaded local `"dnd5e"` compendium packs matching the character's edition by normalized name/slug without overwriting D&D Beyond IDs or computed bonuses.
- Wire a compact Spell & Pact Slot tracker, **Short Rest** / **Long Rest** controls, spell metadata badges, and automatic local compendium enrichment during D&D Beyond review into `crates/atelier-app/src/main.rs`.
- **Out of scope**: Authenticated D&D Beyond sign-in (`wry`/`keyring`), outbound/inbound live sync, Game Log WebSocket/POST, new Cargo dependencies, campaign SQLite schema version bump, and P2P protocol changes.

## Capabilities

### New Capabilities
*(None)*

### Modified Capabilities
- `system-packs`: Track declarative spell slots (levels 1–9), Pact Magic slots, and derived slot summaries in the built-in `"dnd5e"` pack with automatic refresh on existing campaigns and vault characters.
- `actions-and-combat-math`: Preserve optional external action references and spell metadata on `SheetAction` and provide short and long rest sheet state resets.
- `dndbeyond-importer`: Close raw `character-service/v5` parity gaps (edition detection accuracy, spellcasting ability, spell/pact slots, spell metadata, per-spell/item limited uses, `resetType` `4`, `statId`-backed modifiers, extended `characterValues` overrides) and optionally enrich imported sheets from loaded local compendium packs.

## Impact

- `crates/atelier-core`: `src/packs/dnd5e.json`, `src/packs/dnd5e.rhai`, `src/combat.rs`, `src/importers/dndbeyond.rs`.
- `crates/atelier-app`: `src/main.rs`.
- Zero new external crates (`Cargo.toml` unchanged), zero campaign SQLite schema version bump, and zero P2P protocol changes.
