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
The system SHALL bundle a built-in `"dnd5e"` system pack defining declarative character sheet sections, derived values, grouped check roll actions, and a modular `setup` specification exposing `D&D 5e (2014)` (`edition = "2014"`) and `D&D 5.5e (2024)` (`edition = "2024"`) single-select options and named presets whose selection is stored in `_config.edition`.

#### Scenario: Computing D&D ability modifiers, proficiency, and advantage check expressions
- **WHEN** a `"dnd5e"` character sheet is evaluated for derived values and a roll action under a selected roll mode
- **THEN** the pack computes the script-defined derived values and emits the corresponding dice expression

#### Scenario: Selecting 2014 or 2024 edition presets in the D&D system pack
- **WHEN** a caller derives default setup selections or selects either the `5e (2014)` or `5.5e (2024)` preset for `"dnd5e"` and assembles the concrete pack manifest
- **THEN** validation succeeds, the assembled manifest records `edition` (`"2014"` or `"2024"`) in `_config` without embedded `setup` definitions, and edition-specific sheet fields match the selected preset while remaining compatible with existing `"dnd5e"` actor sheets

### Requirement: Bundle a built-in Cortex system pack validating non-d20 mechanics
The system SHALL bundle a built-in `"cortex"` system pack defining declarative modular setup groups and presets (trait sets, attributes, values with statements and questioning, distinctions, goals, relationships, catalyst dice, SFX lists, stress/trauma tracks, opposition banks/challenge pools, resolution mods, and advancement) plus `Rhai` pool formulas without storing third-party rules text in the repository.

#### Scenario: Building and customizing a Cortex modular pack and dice pool
- **WHEN** a `"cortex"` campaign uses default, preset, or custom module selections and a sheet selects trait dice, questioned values, zero-cost corruption tracks, goals, catalyst dice, opponent stress, threshold exclusions, or target modifiers
- **THEN** derived evaluation summarizes the assembled pool, resource deltas, value step budget, catalyst cap status, and active opposition dice while roll actions emit valid `pool(...)` expressions matching the selected modules and roll mode

### Requirement: Bundle a built-in Pathfinder system pack validating five-tier proficiency and degree-of-success mechanics
The system SHALL bundle a built-in `"pathfinder"` system pack defining five-rank proficiencies, attribute modifiers, defenses, strikes with MAP, four-tier check expressions, recovery checks, GM DC helpers, and modular variant presets via declarative JSON and `Rhai` without storing third-party rules text.

#### Scenario: Computing Pathfinder five-tier proficiency, defenses, strikes, MAP, and four-degree checks
- **WHEN** a `"pathfinder"` character sheet sets level, attributes, proficiency ranks, armor/shield values, weapon traits, or a target DC and evaluates derived values or roll actions
- **THEN** the pack computes proficiency bonuses, AC, saves, perception, attack bonuses, and damage formulas accurately, applies standard or agile MAP and fortune/misfortune modes, and emits `pool(...;tie_wins;degree_step=10;nat_shift)` check expressions when a target DC is present

#### Scenario: Applying modular Pathfinder variant presets and valued condition penalties
- **WHEN** a `"pathfinder"` campaign selects a preset or modular options (`proficiency_without_level`, `automatic_bonus_progression`, `spellcasting`, `conditions_tracker`, `free_archetype`, or `gm_dc_tools`) and sets valued condition stacks or GM DC levels
- **THEN** the assembled pack adjusts proficiency scaling and automatic potency bonuses from `_config`, resolves non-stacking status and circumstance penalties cleanly, and exposes GM static DC roll actions

### Requirement: Track spell slots, pact magic slots, and derived slot summaries in the D&D system pack
The built-in `"dnd5e"` system pack SHALL declare integer fields for spell slots (`spell_slot_1_used`/`max` through `spell_slot_9_used`/`max`), Pact Magic slots (`pact_slot_level`, `pact_slot_used`, `pact_slot_max`), and a derived `spell_slots_summary` string reporting used counts, while keeping legacy `"dnd5e"` sheets and campaigns valid via automatic pack refresh.

#### Scenario: Evaluating non-zero spell and pact slot summaries on a caster sheet
- **WHEN** a `"dnd5e"` sheet sets `spell_slot_1_max = 4`, `spell_slot_1_used = 1`, `pact_slot_level = 2`, `pact_slot_max = 2`, and `pact_slot_used = 1`
- **THEN** the pack script computes `spell_slots_summary` listing remaining or used counts for level 1 and Pact Magic without including unused zero-max levels

#### Scenario: Refreshing existing campaigns and vault characters with new slot fields
- **WHEN** an existing `"dnd5e"` campaign database or local vault character saved before slot fields existed is reopened
- **THEN** the built-in pack refresh updates the stored manifest and sheet columns cleanly while preserving all existing actor field values

### Requirement: Evaluate active equipped and attuned item stat bonuses in the D&D system pack
The built-in `"dnd5e"` Rhai script SHALL scan `sheet_inventory` for active items (`quantity > 0 && equipped && (!requires_attunement || attuned)`) and apply their `bonuses` to `effective_ac`, saving throws (including death saves), `spell_attack_bonus`, `spell_save_dc`, and effective ability scores (`max(base + additive, max_set)`), propagating effective modifiers into checks, saves, skills, initiative, passive perception, attacks, spellcasting, and hit-die recovery.

#### Scenario: Gating AC, saving throw, and spellcasting bonuses on equipped and attuned state
- **WHEN** a character carries `Sunspire Cloak` (`ac: 1, saving_throws: 1`, requires attunement) and `Starlight Focus` (`spell_attack: 2, spell_save_dc: 2`, requires attunement)
- **THEN** derived stats stay unchanged while unequipped or unattuned, `effective_ac`, all `save_*_bonus`, `death_save_bonus`, `spell_attack_bonus`, and `spell_save_dc` update immediately once equipped and attuned, and all bonuses revert when unequipped or unattuned

#### Scenario: Applying ability-set floor overrides and additive ability bonuses without lowering higher scores
- **WHEN** a character equips and attunes `Iron Gauntlets` (`str_set: 19`) with base STR 10 versus base STR 20, or equips an item with additive `con: 2` alongside `con_set: 19` and `quantity > 1`
- **THEN** base STR 10 rises to effective STR 19 (`str_mod: +4`, propagating to Athletics, STR save, melee attack/damage, and mastery DC), base STR 20 remains 20, `con` evaluates `max(base + 2, 19)`, each active stack row counts once regardless of `quantity > 1`, and older campaigns and vault characters refresh automatically on reopen

#### Scenario: Weapon-local attack and damage bonuses stay scoped to the weapon item
- **WHEN** a character equips `Frost Blade` carrying `bonuses: { attack: 2, damage: 2 }`
- **THEN** `dnd5e.rhai` does NOT add `bonuses.attack` or `bonuses.damage` into sheet-wide `melee_attack_bonus` or `ranged_attack_bonus`; per-weapon bonuses are gated in `extract_actor_actions` against the linked `InventoryItem`
