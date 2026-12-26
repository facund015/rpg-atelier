# Spec Delta

## MODIFIED Requirements

### Requirement: Keep D&D Beyond and compendium notes free of redundant feat and equipment dumps
`parse_dndbeyond_json` SHALL NOT dump feats or equipped items into `feats_notes` or `general_feats`, preserving `origin_feat` on `"2024"` sheets and local notes across merges and edition toggles. `apply_entry_to_sheet` SHALL NOT append compendium entries to `feats_notes`, `general_feats`, `spell_notes`, or `inventory_notes`, and D&D Beyond managed-action checks SHALL match `"ddb_"` IDs.

#### Scenario: Importing a D&D Beyond character or applying compendium feats without duplicating notes
- **WHEN** a `"2014"` or `"2024"` D&D Beyond payload with feats and equipped items is imported via `parse_dndbeyond_json`, or a compendium `"feats"`, `"traits"`, `"spells"`, or `"items"` entry is applied via `apply_entry_to_sheet`
- **THEN** `feats_notes`, `general_feats`, `spell_notes`, and `inventory_notes` remain empty, feats and traits appear in `sheet_features`, spells appear in `sheet_spells`, equipped items appear in `sheet_inventory`, and `"2024"` imports still set `origin_feat`

#### Scenario: Preserving manual local notes across re-import merges and edition toggles
- **WHEN** a character with existing manual text in `feats_notes` or `general_feats` undergoes `merge_dndbeyond_update` or `set_imported_character_edition`
- **THEN** the existing manual note text is preserved without overwriting it or injecting feat or item dumps

### Requirement: Optionally enrich imported D&D Beyond sheets from loaded local compendium packs
When local `"dnd5e"` v2 compendium packs matching the imported character's edition are loaded, enrichment SHALL fill missing action fields (`description`, `range`, `activation`, `spell_level`, `upcast_scaling`, `upcast_note`, `save_ability`, `save_half_on_success`, `attack_type`, `damage_parts`, `healing_formula`, `ritual`, `concentration`, `uses_max`, `recharge`) by normalized name without overwriting D&D Beyond IDs, `external_ref`, or computed bonuses.

#### Scenario: Enriching missing descriptions from a matching local compendium pack
- **WHEN** an imported `"dnd5e"` character contains a spell or feature with an empty description and missing v2 fields and a matching entry exists in a loaded local v2 pack for the same edition, versus when no packs are loaded
- **THEN** enrichment fills only the missing fields while preserving D&D Beyond IDs, `external_ref`, and computed bonuses, and leaves the character unchanged when no matching packs are loaded
