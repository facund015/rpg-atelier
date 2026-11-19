# system-packs Specification

## Purpose
Loads system-agnostic TTRPG packs combining declarative character sheet schemas with sandboxed Rhai rules scripts and bundles a starter D&D pack without hardcoding system rules in core Rust structs.

## Requirements

### Requirement: Load declarative system packs and execute sandboxed Rhai scripts
The system SHALL represent each RPG system as a declarative manifest (pack ID, scene defaults, roll modes, typed sheet sections supporting numeric, bool, text, die-step, choice, trait-list, derived fields, and `gm_only` isolation, optional `config`, optional modular `setup`, and roll actions) paired with a sandboxed `Rhai` script bounded by an operation limit receiving recursive sheet values plus `_config` and `_fields`.

#### Scenario: Evaluating derived fields and scripted roll formulas safely
- **WHEN** a character sheet payload is evaluated against a system pack's `Rhai` script
- **THEN** the engine computes derived numeric/text field values and roll expressions strictly from script evaluation, and terminates any runaway loop cleanly when exceeding its operation budget without crashing or freezing

### Requirement: Support declarative modular setup validation and assembly
When a pack manifest defines a `setup` specification of single-select, multi-select, conditional option groups, and optional named `presets`, the system SHALL expose the setup specification, derive default selections, validate cardinality, preset selections, and conditional dependencies, and assemble a resolved standalone manifest JSON and compiled `SystemPack` without embedded `setup` definitions.

#### Scenario: Validating invalid setup cardinality and assembling selected modules
- **WHEN** a caller supplies fewer selections than a multi-select group's `min` or selects custom single/multi module combinations or declared presets
- **THEN** invalid selections fail with a setup validation error while valid selections and presets produce a concrete manifest merging only the selected sections, config keys, roll modes, and roll actions

### Requirement: Provide a built-in D&D starter system pack via declarative schema and Rhai
The system SHALL bundle a built-in `"dnd5e"` starter system pack defining declarative character sheet sections, derived values, and grouped check roll actions evaluated via its pack manifest and `Rhai` script.

#### Scenario: Computing D&D ability modifiers, proficiency, and advantage check expressions
- **WHEN** a `"dnd5e"` character sheet is evaluated for derived values and a roll action under a selected roll mode
- **THEN** the pack computes the script-defined derived values and emits the corresponding dice expression

### Requirement: Bundle a built-in Cortex system pack validating non-d20 mechanics
The system SHALL bundle a built-in `"cortex"` system pack defining declarative modular setup groups and presets (trait sets, attributes, values with statements and questioning, distinctions, goals, relationships, catalyst dice, SFX lists, stress/trauma tracks, opposition banks/challenge pools, resolution mods, and advancement) plus `Rhai` pool formulas without storing third-party rules text in the repository.

#### Scenario: Building and customizing a Cortex modular pack and dice pool
- **WHEN** a `"cortex"` campaign uses default, preset, or custom module selections and a sheet selects trait dice, questioned values, zero-cost corruption tracks, goals, catalyst dice, opponent stress, threshold exclusions, or target modifiers
- **THEN** derived evaluation summarizes the assembled pool, resource deltas, value step budget, catalyst cap status, and active opposition dice while roll actions emit valid `pool(...)` expressions matching the selected modules and roll mode
