# Proposal

## Why

Three gaps currently conflict on `"dnd5e"` character sheets and D&D Beyond imports. First, real D&D Beyond subclassed casters import zero spell and Pact Magic slots because `extract_spell_and_pact_slots` stops on `null` `/subclassDefinition/spellRules` pointers and applies default zero-valued `overrideSpellSlots` entries over derived totals. Second, spells and spell slots are split across three overlapping UI cards (`Actions, Spells & Features`, `Rests & Spell Slots`, and the raw `Spellcasting` pack section with ten zero-value rows). Third, casting a leveled spell does not automatically spend a spell or Pact Magic slot or push that change back to D&D Beyond.

## What Changes

- Fix D&D Beyond spell and Pact Magic slot extraction so `null` or empty `subclassDefinition.spellRules` objects fall back cleanly to `definition.spellRules`, both 20-row (1-indexed) and 21-row (0-indexed) `levelSpellSlots` tables resolve accurately, and default zero-valued `overrideSpellSlots` entries do not overwrite derived slot maximums.
- Rename the `"dnd5e"` `Actions, Spells & Features` card to `Actions & Features`, removing spell rows from it and scoping its `+ Custom` builder to `Attack` and `Feature`.
- Replace the raw `"spellcasting"` pack section wall of ten slot rows and the duplicate slot controls inside `Rests & Spell Slots` with a single unified `Spellcasting` card (leaving a compact `Rests` bar with `Short Rest` and `Long Rest`). The unified card displays casting stats (`spellcasting_ability`, misc bonus, Spell Attack, Spell Save DC, `Concentrating`), interactive non-zero slot trackers with a collapsible `Edit Slot Max` drawer, a `+ Spell` creator, and level-grouped spell rows. Default-collapse `Spellcasting` when a character has no spells and no spell slots.
- Automatically spend an eligible spell or Pact Magic slot when casting a leveled spell (`spell_level > 0`) that has no per-spell `uses_max` on a sheet tracking slots, choosing exact standard slot first, then a qualifying Pact Magic slot (`pact_slot_level >= spell_level`), and exposing explicit `Cast L{n}` upcast triggers when higher slots remain. Propagate slot spends through the existing actor persistence and broadcast path so linked characters with `sync_outbound` enabled push `PUT /spell/slots` or `PUT /spell/pact-magic` to D&D Beyond.

## Out of Scope

- Character Identity section overhaul and deduplication (planned as a separate follow-up change, `dnd5e-character-identity-overhaul`, merging editable identity fields directly into the top actor card).
- Non-`"dnd5e"` system pack sheet layouts.
- Changes to the `dnd5e.json` schema columns (existing SQLite databases, Rhai scripts, Character Vault records, and Offline Drafts remain fully compatible).
- D&D Beyond WebView level-up shortcut.

## Capabilities

### New Capabilities
- None.

### Modified Capabilities
- `dndbeyond-importer`: Clarify and fix D&D Beyond spell slot and Pact Magic slot derivation for `null`/empty `subclassDefinition.spellRules`, 20/21-row `levelSpellSlots` tables, and positive-only `overrideSpellSlots` entries.
- `actions-and-combat-math`: Separate `Actions & Features` from a unified `"dnd5e"` `Spellcasting` card, and automatically spend spell or Pact Magic slots on leveled spell casts with outbound D&D Beyond sync.

## Impact

- `crates/atelier-core/src/importers/dndbeyond.rs`: Slot extraction helpers and unit tests.
- `crates/atelier-core/src/combat.rs`: `SpellSlotSpend`, `SpellSlotPlan`, slot-spend planning and mutation helpers, and unit tests.
- `crates/atelier-app/src/main.rs`: `execute_actor_action_authoritative` slot spending (GM and remote-player outbound sync path), `render_dnd5e_rests_bar`, unified `Spellcasting` card, renamed `Actions & Features` card, live Characters tab skipping duplicate `"spellcasting"` pack section, and headless `egui` tests.
- `openspec/specs/dndbeyond-importer/spec.md` and `openspec/specs/actions-and-combat-math/spec.md` (updated on archive).
- Zero schema migrations and zero new crate dependencies.
