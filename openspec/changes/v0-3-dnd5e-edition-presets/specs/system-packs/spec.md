## MODIFIED Requirements

### Requirement: Provide a built-in D&D starter system pack via declarative schema and Rhai
The system SHALL bundle a built-in `"dnd5e"` system pack defining declarative character sheet sections, derived values, grouped check roll actions, and a modular `setup` specification exposing `D&D 5e (2014)` (`edition = "2014"`) and `D&D 5.5e (2024)` (`edition = "2024"`) single-select options and named presets whose selection is stored in `_config.edition`.

#### Scenario: Computing D&D ability modifiers, proficiency, and advantage check expressions
- **WHEN** a `"dnd5e"` character sheet is evaluated for derived values and a roll action under a selected roll mode
- **THEN** the pack computes the script-defined derived values and emits the corresponding dice expression

#### Scenario: Selecting 2014 or 2024 edition presets in the D&D system pack
- **WHEN** a caller derives default setup selections or selects either the `5e (2014)` or `5.5e (2024)` preset for `"dnd5e"` and assembles the concrete pack manifest
- **THEN** validation succeeds, the assembled manifest records `edition` (`"2014"` or `"2024"`) in `_config` without embedded `setup` definitions, and edition-specific sheet fields match the selected preset while remaining compatible with existing `"dnd5e"` actor sheets
