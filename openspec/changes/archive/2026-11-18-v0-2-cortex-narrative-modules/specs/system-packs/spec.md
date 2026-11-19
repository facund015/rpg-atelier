## MODIFIED Requirements

### Requirement: Support declarative modular setup validation and assembly
When a pack manifest defines a `setup` specification of single-select, multi-select, conditional option groups, and optional named `presets`, the system SHALL expose the setup specification, derive default selections, validate cardinality, preset selections, and conditional dependencies, and assemble a resolved standalone manifest JSON and compiled `SystemPack` without embedded `setup` definitions.

#### Scenario: Validating invalid setup cardinality and assembling selected modules
- **WHEN** a caller supplies fewer selections than a multi-select group's `min` or selects custom single/multi module combinations or declared presets
- **THEN** invalid selections fail with a setup validation error while valid selections and presets produce a concrete manifest merging only the selected sections, config keys, roll modes, and roll actions

### Requirement: Bundle a built-in Cortex system pack validating non-d20 mechanics
The system SHALL bundle a built-in `"cortex"` system pack defining declarative modular setup groups and presets (trait sets, attribute and value styles with statements and inline 3x questioning, distinction modes, goals, relationships, catalyst dice, SFX catalogs, 3/5/6-track stress/trauma, combined opposition banks and challenge pools, resolution modifiers including `exclude_max=2`, `keep1`, and advancement), and `Rhai` formulas emitting parameterized pool expressions without storing third-party rules text in core code or documentation.

#### Scenario: Building and customizing a Cortex modular pack and dice pool
- **WHEN** a `"cortex"` campaign uses default, preset, or custom module selections and a sheet selects trait dice, questioned values, zero-cost corruption tracks, goals, catalyst dice, opponent stress, threshold exclusions, or target modifiers
- **THEN** derived evaluation summarizes the assembled pool, resource deltas, value step budget, catalyst cap status, and active opposition dice while roll actions emit valid `pool(...)` expressions matching the selected modules and roll mode
