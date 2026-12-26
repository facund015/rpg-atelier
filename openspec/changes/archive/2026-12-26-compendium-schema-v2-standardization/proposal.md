# Proposal

## Why

External compendium packs (`schema_version: 1`) and `rpg-atelier`'s compendium apply, preview, and combat pipelines have drifted behind the canonical sheet contract established by the D&D Beyond importer (`SheetAction`, `InventoryItem`, `SpellUpcastScaling`, gated defenses, clean notes). External spells lose level and upcast scaling (`level` and `higher_levels` vs `spell_level`, `upcast_scaling`, and `upcast_note`), symbolic healing/damage formulas evaluate to `0`, weapons omit ability/finesse/magic bonuses and misclassify thrown weapons, item defenses leak permanently onto base sheets, item charges are dropped, previews hide feat effects and mismatch derived vs external keys, and the 7 external `dnd5e` packs in `rpg-atelier-source` contain extraction bugs and cross-pack schema drift.

## What Changes

- **BREAKING**: Bump external compendium packs from `schema_version: 1` to `schema_version: 2` (`COMPENDIUM_SCHEMA_VERSION = 2`) with strict canonical keys (`spell_level`, `activation`, `range`, `uses_max`, `recharge`, `upcast_scaling`, `upcast_note`, canonical `attack_type`/`save_ability`/`weapon_properties`, symbolic formula tokens, and `"actions"` as a standard category). Existing campaign SQLite snapshots remain readable.
- Standardize `atelier-core` and `atelier-app` onto one canonical normalizer and execution model shared by external packs, D&D Beyond imports, and character-derived snapshots: dynamic symbolic formula and weapon bonus resolution (STR/DEX/finesse/thrown/magic bonuses), item charge trackers, gated-only item defenses, clean notes (no `spell_notes`/`inventory_notes` dumps), edition-safe class/species/background structured apply, unified v2 Compendium Browser previews (including feat `effects` and dedicated `traits`/`actions` previews), upgraded enrichment, PF2e AC/DC key parity, vault roll-mode parity, browser editable-actor fallback, and D&D Beyond `ddb_` managed-action prefix fix.
- Upgrade all 7 `dnd5e` packs in `rpg-atelier-source` via a deterministic JSON-to-JSON standardizer (`scripts/standardize-packs.mjs`) fixing 91 adventuring-gear/poison items misclassified as `"ring"`, a 2024 pact-magic caster class marked `"none"`/`"martial"`, spell upcasting/formulas/saves/damage, item charges/recharge/weapon properties/effects, feat/trait effects, and monster action drift. Fix root extractor bugs and hardcoded Windows paths, update `scripts/SCHEMA_CONTRACT.md`, strengthen `scripts/audit-all-packs.mjs`, and validate all packs with `atelier-core`'s `validate_pack`.

### Out of Scope
- Passive equipped/attuned item stat modifiers (`bonuses.ac`, `bonuses.saving_throws`, `bonuses.spell_attack`, `bonuses.spell_save_dc`, ability-set overrides) in `dnd5e.rhai`.
- Cantrip character-level tier scaling and executable monster `spellcasting`/`lair_actions` extraction.
- Authoring Cortex Prime or Pathfinder external packs in `rpg-atelier-source`.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `compendium-packs`: Require `schema_version: 2` with strict canonical v2 keys and reject legacy v1 manifests and keys on import.
- `actions-and-combat-math`: Canonicalize action/spell/weapon/feature conversion, dynamic symbolic formula tokens, spell-only `spell_level`, `Daily` Long Rest resets, scoped sub-effects, structured class/species/background apply, PF2e AC/DC fallbacks, and bonus-free derived spell snapshots.
- `inventory-and-currency`: Stop leaking item defenses onto base sheets, standardize inventory display metadata, and propagate item `uses_max`/`recharge` trackers.
- `dndbeyond-importer`: Stop writing `spell_notes`/`inventory_notes`, fix `ddb_` managed-action matching, include `spell_misc_bonus`, and upgrade compendium enrichment to v2 fields.
- `desktop-shell`: Unify v2 Compendium Browser previews (with pre-v2 saved-snapshot fallback), separate `"Other Spells"` from Cantrips, fix edition-safe species/subclass display, align editable-actor fallback, and apply roll mode in standalone vault actions.

## Impact

- **`rpg-atelier`**: `schemas/compendium-pack.schema.json`, `schemas/README.md`, `crates/atelier-core/src/{compendium,combat,inventory,importers/dndbeyond}.rs`, `crates/atelier-app/src/main.rs`, and existing v1 pack test fixtures.
- **`rpg-atelier-source`**: `packs/dnd5e/**` (7 packs, 7,352 entries), `scripts/standardize-packs.mjs`, `scripts/extract-*.mjs`, `scripts/SCHEMA_CONTRACT.md`, and `scripts/audit-all-packs.mjs` (separate branch/PR).
- **Migration**: Users with previously installed v1 packs re-import the upgraded v2 packs (clean replacement by matching `pack_id`).
