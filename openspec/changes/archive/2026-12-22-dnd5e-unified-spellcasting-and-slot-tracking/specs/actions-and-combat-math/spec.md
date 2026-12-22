# Spec Delta

## ADDED Requirements

### Requirement: Separate Actions & Features from a unified Spellcasting section on D&D 5e sheets
On `"dnd5e"` sheets in both campaign and Character Vault views, the system SHALL split spells out of `Actions & Features` into a unified `Spellcasting` card, omitting the raw `"spellcasting"` pack section and separate slot rows (leaving `Rests`). The card SHALL hold casting stats, `+ Spell`, `+ Pact` when absent, and level-grouped spells with inline editable slot controls in each level header, collapsed by default when empty.

#### Scenario: Rendering unified Spellcasting and Actions & Features without duplicate controls
- **WHEN** a `"dnd5e"` character sheet with attacks, features, spells, and non-zero standard or Pact Magic slots renders in the Characters tab
- **THEN** `Actions & Features` displays attacks and features (with `+ Custom` limited to `Attack` and `Feature`), `Rests` displays only `Short Rest` and `Long Rest`, the raw 10-row pack `Spellcasting` section and separate `Edit Slot Max` section are omitted, and the unified `Spellcasting` card shows casting stats and spells grouped by level (`Cantrips`, `Level 1`, ...) with interactive remaining and inline-editable max standard and Pact Magic slot controls inside each spell level header (including slot-only headers and zero-max headers that contain spells)

#### Scenario: Collapsing Spellcasting by default for non-casters
- **WHEN** a `"dnd5e"` character sheet has no imported or custom spells and zero standard and Pact Magic slots
- **THEN** the unified `Spellcasting` card renders collapsed by default while keeping `+ Spell` and `+ Pact` accessible when expanded

### Requirement: Automatically spend spell or Pact Magic slots on leveled spell cast with D&D Beyond outbound sync
When casting a leveled spell (`spell_level > 0`) without `uses_max` on a sheet with tracked slots, the system SHALL spend an exact standard slot first, then a qualifying Pact Magic slot (`pact_slot_level >= spell_level`), or support explicit `Cast L{n}` upcasts. It SHALL refuse when exhausted, skip cantrips, limited-use spells, and untracked sheets, and propagate spends through `sync_outbound` to D&D Beyond.

#### Scenario: Spending an exact standard slot, Pact Magic slot, or refusing when exhausted
- **WHEN** a caster casts a level 1 spell without `uses_max` while holding an available level 1 standard slot, then casts again after standard level 1 slots reach zero while holding a level 2 Pact Magic slot, then casts again with no qualifying slots remaining
- **THEN** the first cast increments `spell_slot_1_used`, the second increments `pact_slot_used`, the third refuses without mutating the sheet or rolling effects, and each successful spend triggers outbound sync (`PUT /spell/slots` or `PUT /spell/pact-magic`) when `sync_outbound` is enabled on an owned linked D&D Beyond character

#### Scenario: Leaving cantrips, per-spell limited-use spells, and untracked sheets unaffected while supporting explicit upcast
- **WHEN** a caster casts a cantrip (`spell_level == 0`), a leveled spell with `uses_max > 0`, a leveled spell on a sheet with zero max slots across all levels, or activates an explicit `Cast L{n}` upcast button for a higher available slot
- **THEN** cantrips and untracked sheets spend no slot, limited-use spells decrement only their own `uses_remaining`, and `Cast L{n}` increments `spell_slot_{n}_used` (or `pact_slot_used` if chosen) and propagates the update through the outbound sync pipeline
