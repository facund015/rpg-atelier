# Proposal

## Why

Cantrips stay stuck at base dice when a character levels up because D&D Beyond `"characterlevel"` scaling metadata and v2 compendium cantrip tier notes are ignored. Meanwhile, structured v2 monster `spellcasting` and `lair_actions` blocks render only as read-only preview text instead of executable `SheetAction` entries. This implements Issue #106 (deferred from PR #103).

## What Changes

- Add `UpcastMode::CharacterLevel` to `SpellUpcastScaling` (`crates/atelier-core/src/combat.rs`) with `#[serde(alias = "level", alias = "character_level")]` on `UpcastLevelStep.slot_level`, plus `parse_cantrip_scaling_text` and `resolve_cantrip_for_character_level` evaluated dynamically against the actor's `level` in `extract_actor_actions` (including automatic fallback parsing of saved v2 `upcast_note` strings on existing sheets without re-importing).
- Update `crates/atelier-core/src/importers/dndbeyond.rs` to parse `"characterlevel"` entries from `atHigherLevels` (`higherLevelDefinitions` / `points`) on cantrips (`level == 0`) into `UpcastMode::CharacterLevel` scaling rules while keeping cantrip slot upcasting disabled, preserving them across `merge_dndbeyond_update` and `set_imported_character_edition`.
- Update `crates/atelier-core/src/compendium.rs`:
  - Parse cantrip tier notes in `action_value_from_obj` when applying v2 spells (`spell_level == 0`).
  - Convert monster `lair_actions` (strings or objects) in `build_creature_sheet_from_compendium` into structured executable `SheetAction`-compatible objects (extracting optional title, `DC <N> <Ability>` save, `save_half_on_success`, `+<N> to hit`, and `<dice> <damage_type>` damage parts while preserving full `description` for statblock preview).
  - Convert monster `spellcasting` (and nested `spellcasting.innate`) in `build_creature_sheet_from_compendium` into `spellcasting_ability`, `spell_slot_1_max`..`spell_slot_9_max` (from `lists.slots`), and executable `sheet_spells` entries for `cantrips`, `at_will`, `<N>_per_day` (`uses_max`/`uses_remaining`/`recharge: "Daily"`), and `slots["1".."9"]`, extracting `save_dc` and `attack_bonus` (with description fallback).
  - Add `enrich_creature_spells_from_compendium(&mut sheet, edition, &CompendiumRegistry)` to enrich monster `sheet_spells` from loaded same-edition `"spells"` packs (stripping trailing `(...)` qualifiers, pre-applying `(level N version)` upcast scaling, and stamping monster `attack_bonus`/`save_dc`).
- Update `crates/atelier-core/src/combat.rs` to include `("lair_actions", "lair_action")` in `extract_actor_actions` (with raw-string fallback for previously spawned monsters) and `apply_dnd5e_rest`, and classify `"lair_action"` / `"Lair Action"` as active abilities in `is_active_activation` / `is_active_ability`.
- Update `crates/atelier-app/src/main.rs`:
  - Call `enrich_creature_spells_from_compendium` in `spawn_monster_from_compendium`.
  - Display `UpcastMode::CharacterLevel` tier badges cleanly in `render_unified_spellcasting_card` and `format_upcast_scaling_summary` without offering slot upcasting on cantrips.

## Capabilities

### New Capabilities
- None.

### Modified Capabilities
- `actions-and-combat-math`: Support `UpcastMode::CharacterLevel` dynamic cantrip tier scaling by actor `level`, including automatic parsing of v2 cantrip scaling text and saved-note fallback.
- `dndbeyond-importer`: Import D&D Beyond `"characterlevel"` scaling metadata on cantrips into `UpcastMode::CharacterLevel` while keeping slot upcasting disabled and preserving scaling across merges and edition switches.
- `monsters-and-token-hp`: Extract executable monster `spellcasting` (including nested `innate`), slot tables, per-day/at-will/cantrip lists, and `lair_actions` into `SheetAction` entries with optional same-edition spell-pack enrichment.

## Impact

- Code: `crates/atelier-core/src/{combat.rs,compendium.rs,importers/dndbeyond.rs}` and `crates/atelier-app/src/main.rs`.
- No SQLite schema migration, network protocol change, or external pack schema bump required.

## Out of Scope

- Multi-beam attack splitting (multi-beam notes remain descriptive text in `upcast_note`).
- Non-`"dnd5e"` system packs.
- Custom UI editor for cantrip tier tables.
- Automated `regional_effects` execution.
