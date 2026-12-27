# Design

## Context

See `proposal.md` for motivation. Currently `SpellUpcastScaling` (`crates/atelier-core/src/combat.rs`) only supports `UpcastMode::PerSlotLevel` and `UpcastMode::AtSlotLevel` for leveled spells (`spell_level > 0`), and `extract_at_higher_levels` in `crates/atelier-core/src/importers/dndbeyond.rs` returns early on `scaleType == "characterlevel"`. In `rpg-atelier-source`, 2014 and 2024 v2 cantrips leave `upcast_scaling` empty and store tier progressions in prose `upcast_note` (e.g., `"5th level (2d10), 11th level (3d10), and 17th level (4d10)"` or `"levels 5 (2d10), 11 (3d10), and 17 (4d10)"`).

For creatures, `build_creature_sheet_from_compendium` (`crates/atelier-core/src/compendium.rs`) copies `lair_actions` and `spellcasting` straight onto the sheet map for read-only preview (`render_creature_preview` in `main.rs`), while `extract_actor_actions` neither reads `lair_actions` nor converts `spellcasting` lists into executable `sheet_spells`.

## Goals / Non-Goals

**Goals:**
- Represent cantrip character-level tier scaling uniformly across D&D Beyond imports, v2 compendium spells, and legacy saved sheets using a single `UpcastMode::CharacterLevel` variant.
- Resolve cantrip damage dynamically against the actor's live `level` inside `extract_actor_actions` without mutating stored base formulas.
- Extract executable monster `spellcasting` (slotted, innate, cantrips, at-will, `<N>_per_day`, and nested `spellcasting.innate`) and `lair_actions` (structured or raw string) with deterministic IDs, accurate DCs/attack bonuses/uses, and optional same-edition spell-pack enrichment.

**Non-Goals:**
- Splitting multi-beam cantrips into multiple attack rolls (descriptive beam notes remain in `upcast_note`).
- Automating `regional_effects` or adding a UI editor for cantrip scaling tables.
- Changing non-`"dnd5e"` system packs or external pack schemas.

## Decisions

### 1. Dynamic `UpcastMode::CharacterLevel` scaling semantics
Add `CharacterLevel` to `UpcastMode` and `#[serde(alias = "level", alias = "character_level")]` on `UpcastLevelStep.slot_level` in `crates/atelier-core/src/combat.rs`. Each step stores the **additive delta** added to the base formula via `combine_dice_formulas` (matching `AtSlotLevel` and D&D Beyond `higherLevelDefinitions` where a tier entry at level 5 holds `1d8` extra on top of a `1d8` base -> `2d8`).

- `parse_cantrip_scaling_text(note: &str, damage_parts: &[DamagePartSpec]) -> Vec<SpellUpcastScaling>`:
  - Handles 2014 phrasing (`"5th level (2d10), 11th level (3d10), and 17th level (4d10)"`) and 2024 phrasing (`"levels 5 (2d10), 11 (3d10), and 17 (4d10)"`).
  - Handles dual-part phrasing (`"5 (2d8 or 2d12)"`) when two `damage_parts` exist, producing one `CharacterLevel` rule per `part_index`.
  - Computes each step's additive delta by subtracting base die count (when die sides match) from the listed total formula, clamping to positive deltas.
  - Returns an empty vector for non-dice notes (beam counts, range changes, weapon die swaps) while preserving `upcast_note`.
- `resolve_cantrip_for_character_level(action: &SheetAction, char_level: u8) -> SheetAction`:
  - Applies only when `action.spell_level == Some(0)`.
  - If `upcast_scaling` contains `UpcastMode::CharacterLevel` rules, picks the highest step with `step.slot_level <= char_level` per rule and applies `combine_dice_formulas` onto the target damage part (or healing formula).
  - Never mutates the stored JSON in `sheet_spells`, so changing `level` up or down updates both Campaign Characters and Character Vault instantly.
- Inside `extract_actor_actions`, read `level` (defaulting to `1`, clamped `1..=20`), run fallback `parse_cantrip_scaling_text` when a cantrip has empty `upcast_scaling` and a non-empty `upcast_note`, and call `resolve_cantrip_for_character_level`.

Alternative considered: writing pre-scaled dice into `sheet_spells` on level-up. Rejected because it breaks reversibility, drifts when edits happen in Vault vs. Campaign, and requires re-importing already-saved cantrips.

### 2. D&D Beyond `"characterlevel"` import
In `extract_at_higher_levels` (`crates/atelier-core/src/importers/dndbeyond.rs`), map `scaleType == "characterlevel"` to `UpcastMode::CharacterLevel` when parsing cantrips (`level == 0`) instead of returning early:
- Accept `raw_level` in `1..=20` for `CharacterLevel` steps (keeping `1..=9` for `AtSlotLevel`).
- Read `dice`/`die` formulas from `higherLevelDefinitions` or `points`.
- `action_requires_spell_slot` already returns `None` for `spell_level == Some(0)`, so cantrips never spend spell slots or display slot-upcast buttons.
- Existing `merge_dndbeyond_update` and `set_imported_character_edition` preserve `upcast_scaling` and `upcast_note` automatically.

### 3. Monster `spellcasting` and `lair_actions` extraction + enrichment
In `crates/atelier-core/src/compendium.rs`:
- `build_creature_sheet_from_compendium`:
  - **Lair actions**: convert each string (or existing object) in `data.lair_actions` into an executable object preserving full `description`, `activation: "Lair Action"`, `category: "lair_action"`, deterministic `id: "monster_lair:{idx}"`, optional title extracted before `:` or `.` (short lead-in <= 40 chars), `save_ability` / `save_dc` from `"DC <N> <Ability> saving throw"`, `save_half_on_success` from `"half as much damage"` / `"half damage"`, `attack_bonus` from `"+<N> to hit"`, and `damage_parts` from `"(<dice>) <type> damage"` or `"<dice> <type> damage"`. Keep `render_creature_preview` working cleanly since it handles both objects and strings.
  - **Spellcasting**: process `data.spellcasting` and optional nested `data.spellcasting.innate`:
    - Extract `ability` (normalized to lowercase 3-letter key), `save_dc`, and `attack_bonus` (with description fallback scanning `"spell save DC <N>"` and `"+<N> to hit"`).
    - Copy `lists.slots["1".."9"].slots` into `spell_slot_{1..9}_max` (if not already populated).
    - Emit executable `sheet_spells` entries for `cantrips` (`spell_level: 0`, at will), `at_will` (no uses), `<N>_per_day` (`uses_max: N`, `uses_remaining: N`, `recharge: "Daily"`), and `slots["1".."9"].spells` (`spell_level: lvl`).
    - Use deterministic IDs (`monster_spell:{slug}` and `monster_innate:{slug}`), strip trailing `(...)` qualifiers when storing lookup base name, record `(level N version)` as `cast_level_override` if present, keep other qualifiers in display name or `description`, and stamp monster `save_dc` / `attack_bonus` metadata (`monster_save_dc`, `monster_attack_bonus`) so spells never fall back to wrong PC defaults.
- `enrich_creature_spells_from_compendium(sheet: &mut Map<String, Value>, edition: Option<&str>, registry: &CompendiumRegistry)`:
  - Matches each monster spell entry by normalized base name against loaded same-edition `"spells"` packs.
  - Fills missing description, range, activation, `spell_level`, `attack_type`, `save_ability`, `save_half_on_success`, `damage_parts`, `healing_formula`, `ritual`, `concentration`, and `upcast_scaling`/`upcast_note`.
  - Pre-applies `cast_level_override` via `resolve_action_for_cast_level` when present (e.g., `(level 5 version)`).
  - Re-stamps the monster's `attack_bonus` / `save_dc` when the spell uses an attack roll or saving throw so monster DCs stay exact.

In `crates/atelier-core/src/combat.rs`:
- Add `("lair_actions", "lair_action")` to `extract_actor_actions` SOURCES and `apply_dnd5e_rest` ACTION_ARRAYS.
- Support raw string items in `lair_actions` inside `extract_actor_actions` using the shared lair-action parser helper so previously spawned monsters gain executable lair actions immediately.
- Classify `"lair_action"` / `"Lair Action"` as active in `is_active_activation` and `is_active_ability`.

### 4. UI presentation (`crates/atelier-app/src/main.rs`)
- Call `enrich_creature_spells_from_compendium` in `spawn_monster_from_compendium` using `self.current_campaign_edition()` and `&self.compendium_registry`.
- In `render_unified_spellcasting_card` and `format_upcast_scaling_summary`, show concise tier scaling tags (e.g. `Scales L5/11/17`) for `UpcastMode::CharacterLevel` instead of `Upcast scales`, and never show slot-upcast controls on cantrips.

## Risks / Trade-offs

- [Monster spell name qualifiers] → Strip trailing `(...)` only for lookup and `(level N version)` parsing; keep original qualifiers visible in name or description so DM context is preserved.
- [No loaded spell pack when spawning monster] → `build_creature_sheet_from_compendium` still creates executable `sheet_spells` entries with monster DC/attack bonus and per-day uses; enrichment enhances them cleanly when a pack is mounted.
- [Cantrip delta math on non-matching die sizes] → If parsed tier totals cannot be cleanly subtracted from base dice, fall back to storing descriptive `upcast_note` rather than emitting wrong rolled dice.
- [Legacy spawned monsters with string `lair_actions`] → Parsing raw strings inside `extract_actor_actions` keeps previously saved campaigns working without a SQLite migration.
