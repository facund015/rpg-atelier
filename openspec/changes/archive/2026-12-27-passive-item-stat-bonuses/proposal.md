# Proposal

## Why

External v2 compendium items carry passive stat modifiers (`bonuses.ac`, `bonuses.saving_throws`, `bonuses.spell_attack`, `bonuses.spell_save_dc`, additive ability bonuses, and ability-set overrides), but `InventoryItem` currently discards them on import and `dnd5e.rhai` ignores equipped and attuned item stat modifiers. This implements Issue #105 (deferred from PR #103) so equipping or attuning magic gear updates derived stats automatically without manual sheet edits.

## What Changes

- Add optional `bonuses: ItemStatBonuses` to `InventoryItem` in `crates/atelier-core/src/inventory.rs`, populated from v2 compendium `data.bonuses` (including `attack` and `damage` for Inventory display, never `data.ac_bonus`, avoiding shield double-counting), serialized only when non-empty, and preserved in character-derived snapshots (`crates/atelier-core/src/compendium.rs`). On D&D Beyond imports and enrichment, keep passive AC/saves/ability bonuses empty so already-baked stats are never double-counted, while moving inventory-linked weapon `magic` bonuses and wand/focus `spell-attacks`/`spell-save-dc` bonuses onto `InventoryItem.bonuses` and `SheetAction` misc fields so equipping/unequipping toggles them dynamically.
- Add optional `damage_bonus_misc` and `source_item_id` on `SheetAction` (`crates/atelier-core/src/combat.rs`) and gate item-linked weapon attack/damage bonuses in `extract_actor_actions` against `InventoryItem::is_active_effect()` (with legacy fallback for saved Compendium weapons matched by `compendium_ref` and D&D Beyond weapons matched by `ddb_atk_*` -> `ddb_item_*`). Also add active inventory `spell_attack` / `spell_save_dc` bonuses dynamically to baked spells (`attack_bonus: Some(_)` / `save_dc: Some(_)`), without double-counting dynamic spells that read `derived`.
- Update `crates/atelier-core/src/packs/dnd5e.rhai` to scan active `sheet_inventory` rows (`quantity > 0 && equipped && (!requires_attunement || attuned)`) and apply `ac`, `saving_throws`, `spell_attack`, `spell_save_dc`, additive ability bonuses (`str`..`cha`), and ability-set floors (`str_set`..`cha_set` via `max(base + add, max_set)`) across derived stats (`effective_ac`, ability modifiers, checks, saves, death saves, skills, passive perception, initiative, melee/ranged/spell bonuses, spell save DC, and hit-die recovery). Existing campaigns and Character Vault records pick up the updated script automatically on reopen via built-in `"dnd5e"` refresh.
- Display concise `Bonuses (Active)` or `Bonuses (Inactive)` summaries on Inventory rows in `crates/atelier-app/src/main.rs` alongside existing `Res` and `Imm` summaries, and request an immediate repaint when two-column edits mutate the sheet.

## Capabilities

### New Capabilities
- None.

### Modified Capabilities
- `inventory-and-currency`: Persist, snapshot, and display optional passive item stat bonuses on `InventoryItem` with `is_active_effect()` gating and zero D&D Beyond double-counting.
- `system-packs`: Evaluate active equipped and attuned item stat bonuses and ability-set floors in the built-in `"dnd5e"` Rhai script.

## Impact

- Code: `crates/atelier-core/src/{inventory.rs,combat.rs,compendium.rs,packs/dnd5e.rhai,importers/dndbeyond.rs,system_pack.rs}`, `crates/atelier-app/src/main.rs`, and `crates/atelier-net/src/session.rs`.
- No SQLite schema migration, network protocol change, or external pack schema bump required.

## Out of Scope

- Custom `+ Item` UI bonus editors.
- `bonuses.initiative_advantage`, `bonuses.ability_checks`, or individual skill bonuses (`athletics`, `sleight_of_hand`, `survival`).
- Non-`"dnd5e"` system packs.
- Moving D&D Beyond baked AC/saves/ability modifier reduction onto `InventoryItem.bonuses`.
