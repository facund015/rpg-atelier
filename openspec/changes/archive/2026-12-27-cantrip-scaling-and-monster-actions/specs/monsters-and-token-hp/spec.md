# Spec Delta

## ADDED Requirements

### Requirement: Extract executable monster spellcasting and lair actions from v2 creature entries
`build_creature_sheet_from_compendium` and `extract_actor_actions` SHALL map v2 monster `spellcasting` (including nested `innate`), slot tables, `cantrips`/`at_will`/`<N>_per_day` lists, and `lair_actions` into executable `SheetAction` entries with accurate bonuses, DCs, damage, and use counters, enriching monster spells from loaded same-edition spell packs when available.

#### Scenario: Extracting slotted, innate, and per-day monster spells with optional spell-pack enrichment
- **WHEN** a creature entry such as `Shadow Archon` carries `spellcasting` (with `ability`, `save_dc`, `attack_bonus`, `lists.slots`, `cantrips`, `at_will`, `2_per_day`, and a `(level 5 version)` qualifier) plus a nested `innate` block, and a matching-edition spell pack is loaded
- **THEN** the built sheet sets `spellcasting_ability` and `spell_slot_*_max`, emits executable `sheet_spells` entries with deterministic IDs, stamps monster `save_dc` and `attack_bonus`, sets `uses_max`/`uses_remaining`/`recharge: "Daily"` on per-day entries, enriches matching spells from the pack, and pre-applies `(level 5 version)` upcast scaling

#### Scenario: Extracting executable lair actions from string and object entries
- **WHEN** a creature entry such as `Cinder Drake` includes `lair_actions` strings containing `DC 15 Dexterity saving throw`, `21 (6d6) fire damage`, and `half as much damage` (or a previously spawned monster stores raw `lair_actions` strings)
- **THEN** `build_creature_sheet_from_compendium` emits structured executable `lair_actions` objects preserving full `description` for preview, `extract_actor_actions` exposes them as active executable actions with DC, save ability, damage, and half-on-success (including raw-string fallback for legacy spawned monsters), and Long Rest preserves non-daily recharge semantics
