## ADDED Requirements

### Requirement: Parse D&D Beyond spellcasting slots, extended overrides, stat-backed modifiers, and edition accuracy
The D&D Beyond importer SHALL populate `spellcasting_ability`, spell slots (levels 1–9), Pact Magic slots, spell metadata, per-spell and item `limitedUse` entries, `external_ref`, `resetType` `4` as `"None"`, `statId`-backed modifiers, and extended `characterValues` overrides. It SHALL preserve clamped slot usage across updates and edition switches, and SHALL NOT classify non-legacy 2014 supplements as 2024 based on `isLegacy: false` alone.

#### Scenario: Parsing spell slots, pact magic, external references, overrides, and edition accuracy
- **WHEN** a D&D Beyond v5 payload includes a non-legacy 2014 class (`isLegacy: false`, non-2024 `sourceId`), class `spellCastingAbilityId`, spell and pact slots, spell metadata, charged item and spell `limitedUse` counters, `resetType: 4`, a `statId`-backed modifier, and `characterValues` overrides
- **THEN** the importer detects edition `"2014"`, sets `spellcasting_ability`, spell/pact slot max and used values, `external_ref`, spell metadata, `"None"` recharge, and applied overrides/modifiers, and preserves clamped slot usage through `merge_dndbeyond_update` and `set_imported_character_edition`

### Requirement: Optionally enrich imported D&D Beyond sheets from loaded local compendium packs
When local `"dnd5e"` compendium packs matching the imported character's edition are loaded, the importer SHALL optionally enrich missing descriptions or missing structured action details by normalized name/slug without overwriting D&D Beyond IDs, external references, or computed bonuses.

#### Scenario: Enriching missing descriptions from a matching local compendium pack
- **WHEN** an imported `"dnd5e"` character contains a spell or feature with an empty description and a matching entry exists in a loaded local pack for the same edition, versus when no packs are loaded
- **THEN** enrichment fills only the missing fields while preserving D&D Beyond IDs, `external_ref`, and computed bonuses, and leaves the character unchanged when no matching packs are loaded
