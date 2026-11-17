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
The system SHALL bundle a built-in `"dnd5e"` starter system pack defining character level, HP, AC, abilities (`str` through `cha`), saving throws, all 18 5e SRD skills (per `DEC-013` referencing `https://www.dandwiki.com/wiki/5e_SRD`), and grouped check actions via declarative pack metadata and `Rhai` formulas supporting Normal, Advantage (`2d20kh1`), and Disadvantage (`2d20kl1`) rolls.

#### Scenario: Computing D&D ability modifiers, proficiency, and advantage check expressions
- **WHEN** a D&D character has level `5`, `dex = 16`, and proficiency in `stealth`
- **THEN** the pack evaluates proficiency bonus as `+3`, Dexterity modifier as `+3`, Stealth check bonus as `+6`, and emits `2d20kh1+6` when rolling Stealth with Advantage
