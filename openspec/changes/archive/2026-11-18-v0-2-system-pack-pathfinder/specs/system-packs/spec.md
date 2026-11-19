## ADDED Requirements

### Requirement: Bundle a built-in Pathfinder system pack validating five-tier proficiency and degree-of-success mechanics
The system SHALL bundle a built-in `"pathfinder"` system pack defining five-rank proficiencies, attribute modifiers, defenses, strikes with MAP, four-tier check expressions, recovery checks, GM DC helpers, and modular variant presets via declarative JSON and `Rhai` without storing third-party rules text.

#### Scenario: Computing Pathfinder five-tier proficiency, defenses, strikes, MAP, and four-degree checks
- **WHEN** a `"pathfinder"` character sheet sets level, attributes, proficiency ranks, armor/shield values, weapon traits, or a target DC and evaluates derived values or roll actions
- **THEN** the pack computes proficiency bonuses, AC, saves, perception, attack bonuses, and damage formulas accurately, applies standard or agile MAP and fortune/misfortune modes, and emits `pool(...;tie_wins;degree_step=10;nat_shift)` check expressions when a target DC is present

#### Scenario: Applying modular Pathfinder variant presets and valued condition penalties
- **WHEN** a `"pathfinder"` campaign selects a preset or modular options (`proficiency_without_level`, `automatic_bonus_progression`, `spellcasting`, `conditions_tracker`, `free_archetype`, or `gm_dc_tools`) and sets valued condition stacks or GM DC levels
- **THEN** the assembled pack adjusts proficiency scaling and automatic potency bonuses from `_config`, resolves non-stacking status and circumstance penalties cleanly, and exposes GM static DC roll actions
