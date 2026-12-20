# Design

## Context

See `proposal.md` for motivation. Phase 2 prepares the built-in `"dnd5e"` system pack, `SheetAction` model, and raw `character-service/v5` parser for both full local play and Phase 3 outbound D&D Beyond write-backs (`PUT /spell/slots`, `PUT /spell/pact-magic`, `PUT /action/limited-use`). Existing modules:
- `crates/atelier-core/src/packs/dnd5e.json` and `dnd5e.rhai` (currently `version: "0.3.0"`)
- `crates/atelier-core/src/campaign.rs` (`refresh_builtin_dnd5e_pack` automatically alters table columns on open when manifest JSON or script changes)
- `crates/atelier-core/src/character_vault.rs` (`refresh_builtin_dnd5e_characters` automatically updates manifests and scripts on open)
- `crates/atelier-core/src/combat.rs` (`SheetAction`, `extract_actor_actions`, `upsert_custom_sheet_action`, `reset_action_uses`)
- `crates/atelier-core/src/importers/dndbeyond.rs` (`definition_is_2024`, `collect_active_modifiers`, `extract_spells`, `extract_actions_and_traits`, `extract_inventory_and_weapons`, `merge_dndbeyond_update`, `set_imported_character_edition`)
- `crates/atelier-core/src/compendium.rs` (`CompendiumRegistry`, entries keyed by slug/name per `SCHEMA_CONTRACT.md`)
- `crates/atelier-app/src/main.rs` (`render_char_combat_and_inventory`, `set_dndbeyond_review`)

## Goals / Non-Goals

**Goals:**
- Track spell slots (levels 1–9) and Pact Magic slots using `used`-count fields that match D&D Beyond's Phase 3 `PUT` wire contract directly.
- Support Short Rest and Long Rest resource resets cleanly on both `"2014"` and `"2024"` sheets.
- Close raw v5 parser gaps and fix non-legacy 2014 edition misclassification.
- Optionally enrich missing fields from loaded local `"dnd5e"` compendium packs with zero copyrighted content stored in this repo.

**Non-Goals:**
- No `Cargo.toml` dependency additions, no SQLite `SCHEMA_VERSION` bump, no P2P protocol changes, and no authenticated D&D Beyond requests or WebView code.

## Decisions

1. **Declarative `"dnd5e"` slot fields (`version: "0.4.0"`)**
   - Add `spell_slot_1_used`/`spell_slot_1_max` through `spell_slot_9_used`/`spell_slot_9_max`, plus `pact_slot_level` (`min: 1, max: 5, default: 1`), `pact_slot_used` (`min: 0, max: 4, default: 0`), and `pact_slot_max` (`min: 0, max: 4, default: 0`) under the `spellcasting` section of `dnd5e.json` (`default: 0`, clamped bounds).
   - Add derived `spell_slots_summary` computed in `dnd5e.rhai` showing only levels with `max > 0` (formatted as remaining/max, e.g. `L1 3/4 | Pact L2 1/2`), or `"None"` when all maxima are `0`.
   - Storing `*_used` counts directly matches D&D Beyond's `PUT /spell/slots` and `PUT /spell/pact-magic` wire fields and avoids lossy conversions in Phase 3.
   - Alternative rejected: storing slots in a nested JSON blob outside `dnd5e.json` (loses declarative schema validation and automatic `refresh_builtin_dnd5e_pack` column updates).

2. **Optional `ExternalActionRef`, spell metadata, and `apply_dnd5e_rest` in `combat.rs`**
   - Add `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub struct ExternalActionRef { pub id: i64, pub entity_type_id: i64 }`.
   - Add optional serde-defaulted fields to `SheetAction` with `skip_serializing_if`:
     - `external_ref: Option<ExternalActionRef>`
     - `spell_level: Option<i32>`
     - `prepared: Option<bool>`
     - `ritual: bool`
     - `concentration: bool`
   - Update `parse_action_entry` to preserve these fields when reading from sheet JSON so `extract_actor_actions` and `upsert_custom_sheet_action` round-trip them without altering legacy JSON.
   - Add `RestKind { Short, Long }`, `RestSummary`, and `apply_dnd5e_rest(sheet_json: &str, kind: RestKind, edition: &str) -> Option<(String, RestSummary)>`:
     - **Short rest**: resets `pact_slot_used = 0` and resets `uses_remaining = uses_max` for actions whose `recharge` equals `"Short Rest"` (case-insensitive) across `sheet_attacks`, `sheet_spells`, `sheet_features`, and statblock arrays. Leaves `"Long Rest"`, `"Dawn"`, and `"None"` untouched.
     - **Long rest**: sets `hp = max_hp`, `temp_hp = 0`, `death_save_successes = 0`, `death_save_failures = 0`, resets all `spell_slot_1_used..9_used = 0` and `pact_slot_used = 0`, resets actions with `recharge` in `"Short Rest"`, `"Long Rest"`, or `"Dawn"` (never `"None"`), decrements `exhaustion` by 1 if `> 0`, and restores `hit_dice_remaining`: `"2024"` restores up to `hit_dice_max`; `"2014"` restores `(hit_dice_max / 2).max(1)` clamped to `hit_dice_max`.

3. **Raw `character-service/v5` parser parity in `importers/dndbeyond.rs`**
   - **Edition accuracy**: remove the `def.get("isLegacy").and_then(Value::as_bool) == Some(false)` branch from `definition_is_2024`. Rely on 2024 `sourceId`s (`145 | 148`) plus existing explicit signals (`preferences.use2024Rules`, `configuration.enable2024Rules`, `species`, `heroicInspiration`, `weapon-mastery` modifier, `isOriginFeat` / `"origin"` tag).
   - **Spellcasting ability & misc bonus**: derive `spellcasting_ability` (`"int"`, `"wis"`, `"cha"`) from the primary/first casting class/subclass `spellCastingAbilityId` (mapping `4 -> "int"`, `5 -> "wis"`, `6 -> "cha"`), and accumulate `bonus` modifiers targeting `spell-attacks` or `spell-save-dc` into `spell_misc_bonus` (clamped `-5..=10`).
   - **Spell slots & Pact Magic**: derive `spell_slot_N_max` and `pact_slot_level`/`max` from DDB `spellSlots[]`, `pactMagic[]`, `classes[].definition.spellRules.levelSpellSlots` (with multiclass caster divisors/rounding for full/half/third/pact classes when multiple casting classes exist), and apply `available`/`used` counts to `*_used` clamped to `0..=max`.
   - **Merge & edition-switch preservation**: extend `merge_dndbeyond_update` to refresh `spell_slot_N_max`, `pact_slot_level`, `pact_slot_max`, and `spellcasting_ability`/`spell_misc_bonus` while preserving existing `spell_slot_N_used` and `pact_slot_used` clamped to `0..=new_max`, and carry slot/pact keys through `set_imported_character_edition`.
   - **Action metadata, `external_ref`, `limitedUse`, and `resetType`**:
     - Populate `external_ref: Some(ExternalActionRef { id, entity_type_id })` on DDB actions, spells, and charged items when integer `id` and `entityTypeId` exist.
     - Populate `spell_level`, `prepared` (`alwaysPrepared || prepared`), `ritual`, `concentration`, and per-spell `limitedUse` (`uses_max`, `uses_remaining`, `recharge`) in `parse_spell_entry`.
     - Extract non-weapon charged items with `limitedUse` into `sheet_features` using stable ID `ddb_itemuse_{id}`.
     - Update `format_reset_type`: `Some(4) => Some(String::from("None"))` so rest resets never overwrite manual/non-recharging counters.
   - **`statId`-backed modifiers**: retain `stat_id: Option<i64>` on `RawModifier` and add the resolved ability modifier from `ability_mods` when `m.value` is omitted or combined with `statId` on supported numeric bonus modifiers (e.g., initiative, AC, HP, spell misc, speed).
   - **Extended `characterValues` overrides**: handle `typeId` `4`/`5` (action `maxUses` / `resetType` overrides matched by `valueId`/`entityTypeId`), `12`/`13` (weapon to-hit / damage bonuses matched by `valueId`), `39`/`40`/`41` (save misc/override warnings or bonuses), `23`/`24`/`25` (skill bonus/override warnings), `42`/`43` (initiative bonus/override), and `45`/`46` (speed bonus/override). Unrepresentable per-skill/per-save overrides emit clear non-fatal warnings rather than silently dropping data.

4. **Optional local compendium enrichment (`enrich_character_from_compendium`)**
   - Add `pub fn enrich_character_from_compendium(character: &mut LocalCharacter, registry: &CompendiumRegistry) -> usize` in `crates/atelier-core/src/importers/dndbeyond.rs`.
   - Local packs produced per `SCHEMA_CONTRACT.md` use normalized slug IDs and names (no DDB IDs), so match by `system_id == "dnd5e"`, matching edition (`"2014"` / `"2024"`), category (`"spells"`, `"items"`, `"features"`/`"feats"`/`"traits"`), and normalized name/slug.
   - Only fill empty/missing `description` (and missing `range`/`activation`/`damage_parts`/`healing_formula` when empty on an action). Never overwrite DDB `id`, `external_ref`, `attack_bonus`, `save_dc`, `uses_max`, `uses_remaining`, or `recharge`.
   - Return count of enriched entries so the UI can show a brief status note when enrichment occurred.

5. **Sheet UI ergonomics in `atelier-app/src/main.rs`**
   - Add compact Spell & Pact Slot tracker on `"dnd5e"` sheets (campaign drawer and vault editor) showing only slot levels with `max > 0` (plus Pact Magic row when `pact_slot_max > 0`) with `-`/`+` buttons to spend/restore slots (`0..=max`).
   - Add **Short Rest** and **Long Rest** buttons on `"dnd5e"` campaign sheets and vault editor calling `apply_dnd5e_rest` with the active character's edition.
   - Display concise spell metadata tags (`Lv N`, `Prep`, `Ritual`, `Conc`) on `sheet_spells` cards.
   - Call `enrich_character_from_compendium(&mut imported.character, &self.compendium_registry)` inside `set_dndbeyond_review` when `self.compendium_registry.total_entries() > 0` (and before merge diffing when in update mode? Wait: run after parsing incoming character so diff compares against enriched incoming entries consistently).

## Risks / Trade-offs

- [DDB `levelSpellSlots` vs `spellSlots[]` conventions can differ across casters/multiclasses] -> Prefer explicit `spellSlots[]` / `pactMagic[]` totals when present and fall back to computed multiclass caster tables; emit warnings for unusual combinations.
- [Automatic `refresh_builtin_dnd5e_pack` adds ~22 integer columns to existing `dnd5e_sheets` SQLite tables] -> Column defaults are `0` (safe `ALTER TABLE`), zero data loss, and no `SCHEMA_VERSION` bump required.
- [Compendium name-slug matching could match homonyms across books] -> Filter strictly by `system_id == "dnd5e"`, matching edition, and matching category, and only fill empty fields so mismatches never corrupt DDB stats.
- [Existing tests asserting `dnd5e` `version == "0.3.0"` or relying on `isLegacy: false` to infer 2024] -> Check and update only affected fixtures (e.g., `campaign.rs` test simulating legacy manifest intentionally keeps `"0.3.0"` to verify refresh).
