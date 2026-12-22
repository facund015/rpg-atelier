# Spec Delta

## ADDED Requirements

### Requirement: Keep D&D Beyond and compendium notes free of redundant feat and equipment dumps
`parse_dndbeyond_json` SHALL NOT populate `feats_notes` or `general_feats` with feat lists or equipped item names already imported into `sheet_features` and `sheet_inventory`, while keeping `origin_feat` populated on `"2024"` sheets and preserving existing non-empty local notes across `merge_dndbeyond_update` and `set_imported_character_edition`. `apply_entry_to_sheet` SHALL place `"feats"` and `"traits"` entries in `sheet_features` without appending them to `feats_notes` or `general_feats`.

#### Scenario: Importing a D&D Beyond character or applying compendium feats without duplicating notes
- **WHEN** a `"2014"` or `"2024"` D&D Beyond payload with feats and equipped items is imported via `parse_dndbeyond_json`, or a compendium `"feats"` or `"traits"` entry is applied via `apply_entry_to_sheet`
- **THEN** `feats_notes` and `general_feats` remain empty, feats and traits appear in `sheet_features`, equipped items appear in `sheet_inventory`, and `"2024"` imports still set `origin_feat`

#### Scenario: Preserving manual local notes across re-import merges and edition toggles
- **WHEN** a character with existing manual text in `feats_notes` or `general_feats` undergoes `merge_dndbeyond_update` or `set_imported_character_edition`
- **THEN** the existing manual note text is preserved without overwriting it or injecting feat or item dumps
