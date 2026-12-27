# Design

## Context

See `proposal.md` for motivation. External `rpg-atelier-source` v2 packs already emit structured `data.bonuses` on 238+ non-weapon items (`ac`, `saving_throws`, `spell_attack`, `spell_save_dc`, additive ability keys `str`..`cha`, and floor-override keys `str_set`..`cha_set`), while shields also carry a separate `data.ac_bonus: 2` representing base shield AC (already toggled by `shield_equipped`/`shield_bonus` on `"dnd5e"` sheets). Meanwhile, `SystemPack::build_rhai_sheet` recursively serializes `sheet_json`—including `sheet_inventory`—directly into `dnd5e.rhai`, and both `campaign.rs` (`script_src != latest_script`) and `character_vault.rs` (`ch.script_src != latest_script`) already refresh bundled `"dnd5e"` scripts automatically on reopen.

## Goals / Non-Goals

**Goals:**
- Capture passive stat bonuses cleanly from v2 compendium items without double-counting shield `ac_bonus` or already-baked D&D Beyond stats.
- Compute all passive item bonuses dynamically inside `dnd5e.rhai` from `sheet_inventory`, respecting `quantity > 0 && equipped && (!requires_attunement || attuned)`.
- Surface active vs. inactive bonus summaries in the Inventory UI so users understand why stats changed.

**Non-Goals:**
- Modifying D&D Beyond's baked modifier reduction pipeline or enriching `bonuses` onto D&D Beyond items.
- Supporting `initiative_advantage`, `ability_checks`, or individual skill bonus keys in this change.
- Adding bonus input fields to the `+ Item` creation form.

## Decisions

### 1. Typed `ItemStatBonuses` struct on `InventoryItem`
Add `ItemStatBonuses` in `crates/atelier-core/src/inventory.rs` with `#[serde(default, skip_serializing_if = "is_zero_i64")]` (`skip_serializing_if = "ItemStatBonuses::is_empty"` on `InventoryItem.bonuses`):
- Integer fields: `ac`, `saving_throws`, `spell_attack`, `spell_save_dc`, `attack`, `damage`, `str`, `dex`, `con`, `int`, `wis`, `cha`, `str_set`, `dex_set`, `con_set`, `int_set`, `wis_set`, `cha_set` (all `i64`, default `0`).
- `is_empty(&self) -> bool` checks all fields equal `0`.
- `format_summary(&self) -> String` formats concise signed/set tokens (e.g., `AC +1, Saves +1, Spell Atk +2, Spell DC +2, Atk +2, Dmg +2, STR = 19, CON +2`).
- `from_compendium_data(obj: Option<&Map<String, Value>>) -> Self` reads only `data.bonuses` (never `data.ac_bonus`), accepting integer values via `as_i64()`.
- Update `upsert_inventory_in_map`: when stacking matches an existing row whose `bonuses` are empty and the incoming item has non-empty `bonuses`, backfill `bonuses` while incrementing quantity.
- Update `derive_campaign_compendium_snapshots` (`crates/atelier-core/src/compendium.rs`) to emit non-empty `item.bonuses` into snapshot `data.bonuses`.
- Keep passive AC/save/ability `bonuses` empty on D&D Beyond imports and do NOT copy `bonuses` in `enrich_character_from_compendium`, preventing double-counting against already-reduced D&D Beyond stats.

### 1b. Dynamic weapon and wand/focus gating in `combat.rs`, `compendium.rs`, and `importers/dndbeyond.rs`
- Add optional `damage_bonus_misc: Option<i32>` and `source_item_id: Option<String>` to `SheetAction`.
- Build an `InventoryBonusState` once per `extract_actor_actions(sheet, derived)` call summing active `spell_attack` and `spell_save_dc` from `sheet_inventory`.
- Resolve item link state via `source_item_id`, falling back to `compendium_ref == action.id` (legacy Compendium weapons) and `ddb_atk_*` -> `ddb_item_*` (D&D Beyond weapons). Unlinked custom/monster actions remain unaffected.
- Apply `attack_bonus_misc` and `damage_bonus_misc` only while the linked item satisfies `is_active_effect()` (stripping legacy trailing ` + N` / ` - N` flat damage suffixes when `damage_bonus_misc` is absent and the item is inactive).
- For spells with baked `attack_bonus` or `save_dc`, add active `spell_attack` / `spell_save_dc` dynamically; leave dynamic spells (`None`) reading `derived` unchanged to avoid double-counting.
- In `compendium.rs`, record `source_item_id` on item-derived attacks/effects/charge trackers and store magic weapon bonuses in `attack_bonus_misc` and `damage_bonus_misc` instead of baking `+ magic_dmg` into `damage_parts[0].formula`.
- In `importers/dndbeyond.rs`, extend `extract_item_grants` to capture inventory-linked `magic` bonuses (for weapons) and `spell-attacks`/`spell-save-dc` bonuses (for wands/rods/staves), skip summing inventory-linked `modifiers.item` spell bonuses into `spell_misc_bonus`, and store them on `InventoryItem.bonuses` and weapon misc fields.

Alternative considered: storing raw `serde_json::Map<String, Value>` on `InventoryItem`. Rejected because a typed struct guarantees integer safety, concise summary formatting, clean zero-omission serialization, and avoids arbitrary unvalidated keys flowing into Rhai.

### 2. Evaluating active bonuses inside `dnd5e.rhai`
Add an `item_is_active(item)` helper checking `type_of(item) == "map"`, `quantity > 0`, `equipped == true`, and `!(("requires_attunement" in item) && item["requires_attunement"] == true) || (("attuned" in item) && item["attuned"] == true)`.

Inside `compute_derived(sheet)`:
- Loop over `sheet["sheet_inventory"]` once when present and an array, skipping immediately whenever `!("bonuses" in item)` or `type_of(item["bonuses"]) != "map"` so inventories without bonuses stay far below `MAX_SCRIPT_OPERATIONS = 50_000`.
- Sum additive modifiers: `ac`, `saving_throws`, `spell_attack`, `spell_save_dc`, and `str`..`cha`. Track the maximum floor per ability for `str_set`..`cha_set` (when `> 0`).
- Each active `sheet_inventory` row contributes once regardless of `quantity > 1`.
- Compute effective ability scores: `eff_ab = max2(get_int(sheet, key, 10) + item_add, item_set)`.
- Compute `str_mod`..`cha_mod` from effective ability scores.
- Update `skill_bonus`, `save_bonus`, and `check_bonus` helpers to accept precomputed effective `mod_val` rather than re-reading raw `get_int(sheet, ability_key, 10)`.
- Apply `item_ac` to `effective_ac`, `item_saves` to every `save_*_bonus` and `death_save_bonus`, `item_spell_atk` to `spell_attack_bonus`, and `item_spell_dc` to `spell_save_dc`.
- In `build_roll(sheet, "hit_die_recovery", mode)`, `d.con_mod` already reflects effective `con_mod`.

### 3. Inventory UI summary and live refresh
- In `render_character_sheet_body`, call `ui.ctx().request_repaint()` when `*actor_changed` is true so two-column layout immediately refreshes derived stats and actions on the next frame.
- In `crates/atelier-app/src/main.rs` Inventory row rendering (~line 24317), append `Bonuses (Active): <summary>` or `Bonuses (Inactive): <summary>` whenever `!item.bonuses.is_empty()`, matching the existing `Res (Active/Inactive)` and `Imm (Active/Inactive)` pattern. Because toggling `Eq` or `Att` already calls `set_inventory` and updates `sheet` / `actor_changed`, derived stats and actions recalculate automatically in both Campaign Characters and Character Vault views.

## Risks / Trade-offs

- [Shield double-counting] → `ItemStatBonuses::from_compendium_data` ignores `data.ac_bonus` and reads only `data.bonuses.ac`, keeping base shield AC on `shield_equipped`/`shield_bonus` and magic `+1`/`+2`/`+3` bonuses in `bonuses.ac`.
- [D&D Beyond double-counting] → D&D Beyond imports keep passive AC/saves/ability `bonuses` empty; inventory-linked weapon `magic` and wand/focus `spell-attacks`/`spell-save-dc` bonuses move to `InventoryItem.bonuses` + weapon misc fields instead of static baked values. Previously imported DDB characters pick this up after one DDB refresh.
- [Weapon bonuses stay local] → `dnd5e.rhai` never adds `bonuses.attack` or `bonuses.damage` globally; per-weapon gating runs inside `extract_actor_actions`.
- [Stack-once semantics for `quantity > 1`] → Carrying two copies of an item in one stack applies its bonus once, matching equipped magic gear expectations while still allowing separate unstacked rows when needed.
- [Rhai operation budget on large inventories] → Single linear pass skips non-bonus items immediately with one map-key check, staying well under `MAX_SCRIPT_OPERATIONS`.
