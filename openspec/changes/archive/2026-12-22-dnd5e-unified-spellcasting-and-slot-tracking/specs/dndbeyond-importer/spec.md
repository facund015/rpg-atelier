# Spec Delta

## MODIFIED Requirements

### Requirement: Parse D&D Beyond spellcasting slots, extended overrides, stat-backed modifiers, and edition accuracy
The D&D Beyond importer SHALL populate `spellcasting_ability`, spell slots (levels 1–9), Pact Magic slots, spell metadata, per-spell and item `limitedUse` entries, `external_ref`, `resetType` `4` as `"None"`, `statId`-backed modifiers, and extended `characterValues` overrides. Slot extraction SHALL ignore `null` or empty subclass `spellRules`, support 20- and 21-row `levelSpellSlots` tables, ignore zero-valued default `overrideSpellSlots`, and keep 2014 non-legacy classes as `"2014"`.

#### Scenario: Parsing spell slots, pact magic, external references, overrides, and edition accuracy
- **WHEN** a D&D Beyond v5 payload includes a non-legacy 2014 class (`isLegacy: false`, non-2024 `sourceId`), class `spellCastingAbilityId`, spell and pact slots, spell metadata, charged item and spell `limitedUse` counters, `resetType: 4`, a `statId`-backed modifier, and `characterValues` overrides
- **THEN** the importer detects edition `"2014"`, sets `spellcasting_ability`, spell/pact slot max and used values, `external_ref`, spell metadata, `"None"` recharge, and applied overrides/modifiers, and preserves clamped slot usage through `merge_dndbeyond_update` and `set_imported_character_edition`

#### Scenario: Deriving slots when subclass spellRules is null and overrideSpellSlots contains zeroes
- **WHEN** a D&D Beyond v5 payload contains a casting class whose `subclassDefinition.spellRules` is `null` (or lacks `levelSpellSlots`) while `definition.spellRules.levelSpellSlots` has 20 or 21 rows, and `overrideSpellSlots` includes default entries with `available: 0` or `value: 0`
- **THEN** the importer falls back to `definition.spellRules`, derives the expected level 1–9 or Pact Magic slot maximums, ignores the zero-valued `overrideSpellSlots` entries, and carries repaired slot maximums cleanly through `merge_dndbeyond_update` and `apply_ddb_inbound_live_sync`
