# system-packs Specification

## Purpose
Loads system-agnostic TTRPG packs combining declarative character sheet schemas with sandboxed Rhai rules scripts and bundles a starter D&D pack without hardcoding system rules in core Rust structs.

## Requirements

### Requirement: Load declarative system packs and execute sandboxed Rhai scripts
The system SHALL represent each RPG system as a declarative manifest (pack identifier, display name, typed sheet fields grouped into sections, and rollable actions) paired with a sandboxed `Rhai` rules script constrained by an explicit execution operation limit so derived stats and roll formulas evaluate without hardcoding rules in core Rust structs.

#### Scenario: Evaluating derived fields and scripted roll formulas safely
- **WHEN** a character sheet payload is evaluated against a system pack's `Rhai` script
- **THEN** the engine computes derived field values and roll expressions strictly from script evaluation, and terminates any runaway loop cleanly when exceeding its operation budget without crashing or freezing

### Requirement: Provide a built-in D&D starter system pack via declarative schema and Rhai
The system SHALL bundle a built-in `"dnd5e"` starter system pack defining declarative character sheet sections, derived values, and grouped check roll actions evaluated via its pack manifest and `Rhai` script.

#### Scenario: Computing D&D ability modifiers, proficiency, and advantage check expressions
- **WHEN** a `"dnd5e"` character sheet is evaluated for derived values and a roll action under a selected roll mode
- **THEN** the pack computes the script-defined derived values and emits the corresponding dice expression
