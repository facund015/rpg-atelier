# Tasks

## 1. Item Bonus Model & D&D 5e Script Evaluation (`atelier-core`)

- [x] 1.1 Add `ItemStatBonuses` and optional `InventoryItem.bonuses` (`is_empty`, `format_summary`, `from_compendium_data` ignoring `data.ac_bonus`) in `crates/atelier-core/src/inventory.rs`, emit non-empty `bonuses` in `derive_campaign_compendium_snapshots` (`crates/atelier-core/src/compendium.rs`), update all `InventoryItem` struct literals (`inventory.rs`, `importers/dndbeyond.rs`, `main.rs`) keeping D&D Beyond imports and enrichment free of item `bonuses`, and add unit tests covering v2 parsing, legacy JSON deserialization, and derived snapshot preservation; verify `cargo test -p atelier-core inventory::` and `cargo test -p atelier-core compendium::`.
- [x] 1.2 Update `crates/atelier-core/src/packs/dnd5e.rhai` to scan active `sheet_inventory` items (`quantity > 0 && equipped && (!requires_attunement || attuned)`), apply `ac`, `saving_throws`, `spell_attack`, `spell_save_dc`, additive abilities (`str`..`cha`), and `*_set` floors (`max(base + add, max_set)`), and pass precomputed effective ability modifiers into `skill_bonus`, `save_bonus`, `check_bonus`, `effective_ac`, `spell_attack_bonus`, `spell_save_dc`, melee/ranged/initiative/passive perception/hit-die math; add unit tests in `crates/atelier-core/src/system_pack.rs` (gating, stacking, set-floor never lowering higher base, `quantity > 1` stack-once, unequip/unattune revert, campaign/vault reopen script refresh); verify `cargo test -p atelier-core system_pack::`.

- [x] 1.3 Add `ItemStatBonuses.attack` / `damage` display fields (`inventory.rs`), add `SheetAction.damage_bonus_misc` and `source_item_id` with equip/attune gating (plus legacy `compendium_ref` and `ddb_atk_*` fallback) and dynamic active spell bonuses on baked spells (`combat.rs`), update Compendium weapon generation (`compendium.rs`), and move D&D Beyond inventory-linked weapon `magic` and wand/focus `spell-attacks`/`spell-save-dc` modifiers onto dynamic fields (`importers/dndbeyond.rs`); add unit tests across `inventory.rs`, `combat.rs`, `compendium.rs`, and `dndbeyond.rs`.

## 2. Inventory UI Summary & Full Verification (`atelier-app`)

- [x] 2.1 Render `Bonuses (Active): ...` / `Bonuses (Inactive): ...` summaries on Inventory rows in `crates/atelier-app/src/main.rs` alongside existing `Res`/`Imm` summaries, request immediate repaint when two-column edits change the sheet, and add headless UI tests verifying toggling/unchecking `Eq`/`Att` updates derived AC, saves, spell attack/DC, ability modifiers, weapon attacks/damage (`Frost Blade`), and spell attacks (`Ember Bolt`) live in both Campaign Characters and Character Vault views; verify `cargo test -p atelier-app inventory`.
- [x] 2.2 Run `cargo test -p atelier-core`, `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, and `openspec validate "passive-item-stat-bonuses" --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Sync the `inventory-and-currency` and `system-packs` delta specs, archive the change with `openspec-archive-change`, and open a PR onto `main` closing #105.
