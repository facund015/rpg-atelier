# dndbeyond-importer Specification

## Purpose

Parses and maps public D&D Beyond `character-service/v5` JSON payloads (from Public URL/ID fetch or local `.json` files) into editable `"dnd5e"` Offline Character Vault records without cookie scraping or bundled third-party rules text.

## Requirements

### Requirement: Parse and map D&D Beyond v5 character JSON payloads into offline vault characters
The system SHALL parse D&D Beyond `character-service/v5` JSON payloads (either loaded from a local `.json` file or fetched from a public character URL/ID), detect whether the payload targets `D&D 5e (2014)` or `D&D 5.5e (2024)`, reduce base stats and core modifiers into a valid `"dnd5e"` Offline Character Vault record, and return structured import warnings for any unmapped or overridden fields.

#### Scenario: Importing a local D&D Beyond v5 JSON file with edition detection and modifier reduction
- **WHEN** a user supplies a valid D&D Beyond v5 JSON file containing character name, classes, base ability scores, modifiers, hit points, and skill/save proficiencies
- **THEN** the importer detects the character's edition (`"2014"` or `"2024"`), produces a populated `"dnd5e"` LocalCharacter draft with computed ability totals, level, HP, AC, and proficiencies, and reports any unsupported modifier types as non-fatal warnings

#### Scenario: Rejecting private, unreachable, or malformed D&D Beyond inputs cleanly
- **WHEN** a user submits a malformed URL/ID, an invalid JSON file, or a private D&D Beyond character URL that returns an authorization error
- **THEN** the importer fails with a clear actionable error (instructing the user to set character privacy to Public or upload a local JSON export) without crashing or creating a partial character

### Requirement: Fetch public D&D Beyond characters asynchronously without cookie scraping
The system SHALL normalize D&D Beyond character sheet URLs and numeric IDs to `https://character-service.dndbeyond.com/character/v5/character/{id}?includeCustomItems=true`, perform HTTP requests off the UI thread with bounded timeout and cancellation, and SHALL NEVER request, store, or scrape user session cookies or authentication tokens.

#### Scenario: Normalizing a public character URL and canceling an in-flight fetch
- **WHEN** a user pastes either `https://www.dndbeyond.com/characters/12345678` or `12345678` and starts a fetch, then activates `Cancel` before completion
- **THEN** the client targets the canonical `character-service/v5` URL off the UI thread, aborts cleanly on cancel, and ignores any late response

### Requirement: Import structured attacks, spells, features, defenses, inventory, and currency from D&D Beyond JSON
The D&D Beyond importer SHALL populate `sheet_inventory`, `currency`, `sheet_attacks`, `sheet_spells`, `sheet_features`, `damage_resistances`, `damage_vulnerabilities`, and `damage_immunities` from `character-service/v5` JSON payloads, strip HTML markup from descriptions, enforce mutually exclusive attack/save resolution on `SheetAction`, and preserve all imported structured fields across `set_imported_character_edition`.

#### Scenario: Importing a synthetic D&D Beyond payload preserves structured combat and inventory entries
- **WHEN** a D&D Beyond JSON payload containing coins, weapons, magic gear with resistance modifiers, spells, features, racial traits, feats, and character defenses is parsed via `parse_dndbeyond_json` and toggled between editions via `set_imported_character_edition`
- **THEN** the resulting character sheet contains the matching `currency`, `sheet_inventory`, `sheet_attacks`, `sheet_spells`, `sheet_features`, and defense arrays, and edition switching retains every structured field
