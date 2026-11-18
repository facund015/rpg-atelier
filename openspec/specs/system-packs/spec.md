# system-packs Specification

## Purpose
Loads system-agnostic TTRPG packs combining declarative character sheet schemas with sandboxed Rhai rules scripts and bundles a starter D&D pack without hardcoding system rules in core Rust structs.

## Requirements

### Requirement: Load declarative system packs and execute sandboxed Rhai scripts
The system SHALL represent each RPG system as a declarative manifest (pack identifier, display name, manifest-declared scene defaults, manifest-declared roll modes, typed sheet fields grouped into sections with optional inline pool-toggle bindings and derived keys, and rollable actions) paired with a sandboxed `Rhai` rules script constrained by an explicit execution operation limit so derived stats, derived text summaries, and roll formulas evaluate without hardcoding rules in core Rust structs.

#### Scenario: Evaluating derived fields and scripted roll formulas safely
- **WHEN** a character sheet payload is evaluated against a system pack's `Rhai` script
- **THEN** the engine computes derived numeric/text field values and roll expressions strictly from script evaluation, and terminates any runaway loop cleanly when exceeding its operation budget without crashing or freezing

### Requirement: Provide a built-in D&D starter system pack via declarative schema and Rhai
The system SHALL bundle a built-in `"dnd5e"` starter system pack defining declarative character sheet sections, derived values, and grouped check roll actions evaluated via its pack manifest and `Rhai` script.

#### Scenario: Computing D&D ability modifiers, proficiency, and advantage check expressions
- **WHEN** a `"dnd5e"` character sheet is evaluated for derived values and a roll action under a selected roll mode
- **THEN** the pack computes the script-defined derived values and emits the corresponding dice expression

### Requirement: Bundle a built-in Cortex system pack validating non-d20 mechanics
The system SHALL bundle a built-in `"cortex"` system pack defining die-step sheet sections, inline pool selection toggles, manifest-declared roll modes, and `Rhai` formulas emitting dice-pool expressions without storing third-party rules text in core code or documentation.

#### Scenario: Building a Cortex dice pool from selected sheet traits
- **WHEN** a `"cortex"` character sheet toggles traits rated `d8`, `d10`, and `d6` into the active pool under a keep-2 mode
- **THEN** derived evaluation summarizes the assembled `d8 + d10 + d6` pool and the roll action emits a pool expression keeping the highest two non-excluded dice, tracking excluded `1`s, and reporting the largest unkept die size
