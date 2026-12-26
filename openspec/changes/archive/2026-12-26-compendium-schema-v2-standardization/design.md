# Design

## Context

See `proposal.md` for motivation and out-of-scope items. Key current constraints:
- `atelier-core` defines `COMPENDIUM_SCHEMA_VERSION = 1` (`crates/atelier-core/src/compendium.rs`), `SheetAction` (`crates/atelier-core/src/combat.rs`), `InventoryItem` (`crates/atelier-core/src/inventory.rs`), and the D&D Beyond v5 importer (`crates/atelier-core/src/importers/dndbeyond.rs`).
- External packs in `/Users/facundovecchi/Repos/rpg-atelier-source/packs/dnd5e/**` (7 packs, 7,352 entries) have no raw `dnd/` markdown/CSV inputs stored locally, but retain complete `description` and `higher_levels` text so deterministic JSON-to-JSON standardization works cleanly without losing source text.
- Existing campaign SQLite databases may already store pre-v2 `compendium_snapshots` payloads copied from v1 packs.

## Goals / Non-Goals

**Goals:**
- One canonical `schema_version: 2` contract shared by `schemas/compendium-pack.schema.json`, `rpg-atelier-source` packs, `atelier-core` apply/derivation/enrichment, and `atelier-app` previews.
- Strict rejection of `schema_version: 1` and legacy keys at pack-load time (`load_packs_from_path` / `validate_pack`), with safe rendering fallback for already-saved pre-v2 SQLite snapshots.
- Zero duplication of normalization logic across `dndbeyond.rs`, `compendium.rs`, `combat.rs`, and `main.rs`.

**Non-Goals:**
- Passive equipped/attuned item stat modifiers (`bonuses.ac`, `bonuses.saving_throws`, `bonuses.spell_attack`, `bonuses.spell_save_dc`, ability-set overrides) inside `dnd5e.rhai`.
- Cantrip character-level tier scaling or executable monster `spellcasting`/`lair_actions` extraction.
- Building Cortex Prime or Pathfinder external packs in `rpg-atelier-source`.

## Decisions

### 1. Strict `schema_version: 2` contract and validation
- Bump `COMPENDIUM_SCHEMA_VERSION` from `1` to `2` in `crates/atelier-core/src/compendium.rs`, update `schemas/compendium-pack.schema.json` (`const: 2`) and `schemas/README.md`, and add `"actions"` to `STANDARD_CATEGORIES`.
- Canonical v2 field names (matching `SheetAction` and `derive_campaign_compendium_snapshots`):
  - Spells: `spell_level` (replaces `level`), `activation` (replaces `casting_time`), `range`, `attack_type` (`"melee_spell"` | `"ranged_spell"`), `save_ability` (`"str".."cha"`), `save_half_on_success`, `damage_parts`, `healing_formula`, `uses_max` (replaces `uses`), `recharge`, `ritual`, `concentration`, `upcast_scaling`, `upcast_note` (replaces `higher_levels`).
  - Actions / monster arrays / item & feat `effects[]`: `activation`, `range` (replaces `reach_or_range`), `attack_bonus`, `attack_type`, `save_ability`, `save_dc`, `save_half_on_success`, `damage_parts`, `healing_formula`, `uses_max` (replaces `uses`), `recharge`, `description`.
  - Items: `item_type` (canonical snake_case), `category` (Title Case display), `rarity`, `cost`, `weight`, `requires_attunement`, `attunement_requirement`, `damage_parts`, `weapon_properties` (normalized Title Case tokens, no inline parenthetical dimensions), `range`, `uses_max` (replaces `charges`), `recharge`, `bonuses`, `effects`, `damage_resistances`, `damage_immunities`, `condition_immunities`.
- `validate_v2_entry` runs inside `append_validated_category_entries` and rejects deprecated v1 keys (`level` on spells, `casting_time`, `higher_levels`, `reach_or_range`, `uses` on action entries, `charges` on items) with a clear `CompendiumError::Validation` naming the pack, entry ID, and offending key.
- Existing `compendium_snapshots` rows persisted in campaign SQLite databases bypass pack-manifest loading, so `render_compendium_entry_preview` safely reads canonical v2 keys with fallback to legacy keys so older campaigns never crash or render blank previews.
- **Alternative considered**: Keeping `schema_version: 1` with additive aliases. Rejected per user choice for a strict single canonical v2 schema.

### 2. Shared canonical normalizer and dynamic token/weapon engine (`atelier-core::combat`)
- Centralize normalizers in `crates/atelier-core/src/combat.rs` and reuse across `compendium.rs`, `dndbeyond.rs`, and `main.rs`:
  - `normalize_save_ability(&str) -> Option<&'static str>` (`"str".."cha"`).
  - `normalize_activation(&str) -> String` (Title Case labels matching D&D Beyond: `"Action"`, `"Bonus Action"`, `"Reaction"`, `"Passive"`, etc.).
  - `normalize_recharge(&str) -> Option<String>` (canonical `"Short Rest"`, `"Long Rest"`, `"Dawn"`, `"Daily"`, `"5-6"`, etc.); update `recharge_resets_on` so Long Rest also resets `"day"`/`"daily"`.
  - `parse_uses_value(&Value) -> Option<i32>` (int or leading numeric token, ignoring duration strings like `"10 days"`).
  - `parse_higher_levels_text(&str, has_damage, has_healing) -> (Vec<SpellUpcastScaling>, Option<String>)` for shared use by pack enrichment and DDB enrichment.
- Add optional weapon metadata fields on `SheetAction` with `#[serde(default, skip_serializing_if = "Option::is_none")]`:
  - `attack_ability: Option<String>` (`"str"`, `"dex"`, `"finesse"`, `"spell"`).
  - `attack_bonus_misc: Option<i32>` (e.g., magic weapon `+1/+2/+3` bonus).
- Resolve symbolic formula tokens (`str_mod`, `dex_mod`, `finesse_mod`, `spell_mod`, `prof_bonus`) dynamically inside `parse_action_entry` against the sheet's live ability scores, `proficiency_bonus`, and `spellcasting_ability` (for both `damage_parts` and `healing_formula`). This guarantees formulas such as `2d4 + spell_mod` and `1d8 + finesse_mod + 1` always roll real values and stay accurate after level-ups or stat changes.
- Fix PF2e derived key lookups:
  - `extract_actor_ac`: `derived.effective_ac` -> `derived.ac_total` -> `derived.ac` -> `sheet.*`.
  - `parse_action_entry` save DC fallback: `derived.spell_save_dc` -> `derived.spell_dc` -> `derived.class_dc` -> `sheet.*`.

### 3. Canonical `apply_entry_to_sheet`, inventory, derived snapshots, and D&D Beyond parity
- Lowercase `entry.category` before dispatching in `apply_entry_to_sheet` and `populate_structured_sheet_actions_from_entry`, and handle `"features"` alongside `"feats" | "traits"`.
- Remove `append_sheet_note` calls for `"items"` and `"spells"` so `inventory_notes` and `spell_notes` remain empty like D&D Beyond.
- Remove `merge_defense_strings` for `"items"` so item resistances/immunities live exclusively on `InventoryItem` and obey `InventoryItem::is_active_effect()`.
- Spells: write `spell_level` ONLY when `category == "spell"`; default `prepared: Some(true)` when missing; attach `upcast_scaling` and `upcast_note`.
- Weapons: classify `attack_type` as `"ranged_weapon"` only when not a thrown melee weapon (`!is_thrown`); set `activation: "Action"`; set `attack_ability` (`"finesse"` / `"dex"` / `"str"`) and `attack_bonus_misc` from `bonuses.attack`; append `finesse_mod`/`dex_mod`/`str_mod` + `bonuses.damage` symbolically to `damage_parts[0].formula`.
- Charged items: if `uses_max > 0`, attach `uses_max`/`uses_remaining`/`recharge` to the weapon attack, or create a scoped `sheet_features` charge tracker for non-weapon items.
- Item `effects[]` for spellcasting categories (`wand`, `staff`, `rod`, `scroll`): tag `attack_type` as `*_spell` so `spell_attack_bonus` applies.
- Sub-effect scoping & preservation: scope child `effects[]` IDs (`{snapshot_id}:eff:{idx}`) and display names when generic so multiple feats never overwrite each other; preserve existing `external_ref` and `uses_remaining` on matching updates.
- Structured identity apply: map `"species"` <-> `"race"` in `sheet_patch` according to existing sheet keys/edition so applying a species entry never flips a 2014 sheet into 2024 UI; apply `ClassData.spellcasting.ability` -> `spellcasting_ability`, `SpeciesData.traits` & `BackgroundData.feature` -> `sheet_features`, and `BackgroundData.feat` / Origin feat -> `origin_feat` on 2024 sheets.
- `inventory_item_from_compendium`: prefer Title Case `category` (or title-cased `item_type`), support float `cost`, and surface `attunement_requirement` when non-empty.
- `derive_campaign_compendium_snapshots`: emit canonical v2 keys (`spell_level`, `activation`, `range`, `uses_max`, `recharge`, `upcast_scaling`, `upcast_note`, `item_type`, `category`) and omit PC-specific baked `attack_bonus`/`save_dc` on PC spells so another PC applying the derived snapshot computes their own bonuses.
- `dndbeyond.rs`: fix `is_ddb_managed_action` `"ddb:"` -> `"ddb_"`, include `spell_misc_bonus` in baked DDB spell bonuses (or omit static override for primary casting ability so `dnd5e.rhai` derives live values), and upgrade `enrich_character_from_compendium` to fill canonical v2 fields.

### 4. Desktop UI preview, spell grouping, and vault parity (`atelier-app`)
- `render_compendium_entry_preview`: read canonical v2 keys (with safe pre-v2 fallback for already-saved SQLite snapshots), render feat `effects` **in addition to** `description`, add dedicated `render_trait_preview` and `render_action_preview` renderers, and format `damage_parts`/`upcast_scaling` cleanly instead of dropping unnamed objects.
- `render_unified_spellcasting_card`: place `spell_level: None` spells in an `"Other Spells"` group rather than bucketing them as `"Cantrips"`.
- `render_dnd5e_identity_and_notes`: rely on campaign/pack edition rather than `sheet.contains_key("species")` heuristic alone, and display `subclass` when populated.
- `add_compendium_entry_to_selected_character`: reuse the same editable-actor fallback selection used by `writable_actor_name` (and route to vault when the vault modal is active).
- `execute_vault_action`: accept `actor_roll_mode_id` (`1d20` / `2d20kh1` / `2d20kl1`) to match campaign roll behavior.

### 5. Coordinated `rpg-atelier-source` upgrade (separate repo branch/PR)
- Add deterministic zero-dependency `scripts/standardize-packs.mjs` that upgrades all 7 `packs/dnd5e/**` packs in place from `schema_version: 1` to `schema_version: 2`:
  - Fix 91 `"ring"` misclassifications (check `"adventuring gear"` / `"poison"` before substring `"ring"`).
  - Fix the 2024 pact-magic caster class (`spellcasting.ability: "cha"`, `type: "pact"`, remove `"martial"` tag).
  - Rename legacy keys to strict v2 (`level` -> `spell_level`, `casting_time` -> `activation`, `reach_or_range` -> `range`, `uses` -> `uses_max`, `charges` -> `uses_max`, `higher_levels` -> `upcast_note` + parsed `upcast_scaling`).
  - Normalize `attack_type` (`"melee_spell"` / `"ranged_spell"` on spells), `save_ability`, `activation`, `recharge`, `weapon_properties`, and symbolic healing/damage formulas (`"spell_mod"`).
  - Backfill missed spell `save_half_on_success`, `save_ability`, `damage_parts`, and `healing_formula` from preserved descriptions, populate item `recharge` and missing `uses_max`, and enrich feat/trait `effects[]` where descriptions state uses/recharge/saves/attacks/dice.
- Update `scripts/SCHEMA_CONTRACT.md`, fix root extractor bugs and hardcoded `C:/` paths in `scripts/extract-*.mjs` (using `import.meta.dirname`), and upgrade `scripts/audit-all-packs.mjs` to validate v2 manifests, canonical enums, and absence of legacy keys.
- Cross-validate all 7 upgraded packs using `cargo run -p atelier-core --example validate_pack -- /Users/facundovecchi/Repos/rpg-atelier-source/packs`.

## Risks / Trade-offs

- **Breaking change for previously installed v1 packs** → Clear error message instructs users to re-import upgraded v2 packs (which cleanly replace old packs by `pack_id`), while already-saved campaign SQLite snapshots remain readable in previews.
- **Regex extraction limits on prose descriptions in `standardize-packs.mjs`** → Keep JSON-to-JSON transforms conservative and deterministic; preserve full `description` and `upcast_note` text untouched so no source information is lost, and verify exact counts/enums with `audit-all-packs.mjs` and `validate_pack`.
- **Weapon/formula token resolution on non-D&D systems** → Unknown tokens fall back cleanly to raw evaluation or `0` without panicking, and `SheetAction` keeps full concrete values whenever no tokens are used.

## Migration Plan

1. Merge `rpg-atelier` PR (schema v2 contract, normalizer, apply/preview/combat fixes) and `rpg-atelier-source` PR (upgraded v2 packs, `standardize-packs.mjs`, extractor/validator fixes) together.
2. Users re-import the upgraded v2 packs from `rpg-atelier-source/packs`; existing `pack_id`s trigger clean replacement in the OS compendiums directory.
3. No SQLite migration is required; opening existing campaigns refreshes `campaign-characters` snapshots to v2 automatically via `reconcile_character_compendium_snapshots`.
