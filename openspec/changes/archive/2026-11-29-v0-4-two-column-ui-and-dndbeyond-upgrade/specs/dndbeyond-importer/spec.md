## ADDED Requirements

### Requirement: Import structured attacks, spells, features, defenses, inventory, and currency from D&D Beyond JSON
The D&D Beyond importer SHALL populate `sheet_inventory`, `currency`, `sheet_attacks`, `sheet_spells`, `sheet_features`, `damage_resistances`, `damage_vulnerabilities`, and `damage_immunities` from `character-service/v5` JSON payloads, strip HTML markup from descriptions, enforce mutually exclusive attack/save resolution on `SheetAction`, and preserve all imported structured fields across `set_imported_character_edition`.

#### Scenario: Importing a synthetic D&D Beyond payload preserves structured combat and inventory entries
- **WHEN** a D&D Beyond JSON payload containing coins, weapons, magic gear with resistance modifiers, spells, features, racial traits, feats, and character defenses is parsed via `parse_dndbeyond_json` and toggled between editions via `set_imported_character_edition`
- **THEN** the resulting character sheet contains the matching `currency`, `sheet_inventory`, `sheet_attacks`, `sheet_spells`, `sheet_features`, and defense arrays, and edition switching retains every structured field
