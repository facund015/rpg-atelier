# Tasks

## 1. Fix D&D Beyond spell and Pact Magic slot extraction

- [x] 1.1 Add `resolve_class_spell_rules` and `level_spell_slots_row` helpers in `crates/atelier-core/src/importers/dndbeyond.rs` to skip `null`/empty `/subclassDefinition/spellRules` objects, support 20-row (1-indexed) and 21-row (0-indexed) `levelSpellSlots` tables, and ignore zero-valued default entries in `overrideSpellSlots`. Verify with existing importer tests passing via `cargo test -p atelier-core dndbeyond`.
- [x] 1.2 Add synthetic unit tests in `crates/atelier-core/src/importers/dndbeyond.rs` covering `"subclassDefinition": { "spellRules": null }`, 20-row and 21-row `levelSpellSlots`, zeroed `overrideSpellSlots`, Pact Magic derivation fallback, and preservation through `merge_dndbeyond_update` and `apply_ddb_inbound_live_sync`. Verify with `cargo test -p atelier-core`.

## 2. Add shared spell-slot spend helpers

- [x] 2.1 Add `SpellSlotSpend`, `SpellSlotPlan`, `sheet_has_any_spell_slots`, `plan_spell_slot_spend`, `available_upcast_slots`, and `spend_spell_slot` in `crates/atelier-core/src/combat.rs` implementing precedence (exact standard slot -> qualifying Pact Magic slot -> exhausted, plus explicit preferred upcast level).
- [x] 2.2 Add unit tests in `crates/atelier-core/src/combat.rs` covering exact standard spend, Pact Magic fallback, exhausted refusal, cantrips/no-slot sheets, explicit upcast, and clamping. Verify with `cargo test -p atelier-core combat`.

## 3. Separate `Actions & Features` and build unified `Spellcasting` card

- [x] 3.1 Add `preferred_slot_level: Option<u8>` to `ClientRequest::ExecuteActorAction` in `crates/atelier-net/src/protocol.rs` (and `NetEvent::RemoteExecuteActorAction` in `crates/atelier-net/src/session.rs`) plus roundtrip test coverage. Verify with `cargo test -p atelier-net -- --test-threads=1`.
- [x] 3.2 Update `execute_actor_action` and `execute_actor_action_authoritative` in `crates/atelier-app/src/main.rs` to plan and spend spell/Pact slots for leveled spells without `uses_max`, refuse cleanly when exhausted, record the spent slot in status output, and persist via `save_and_broadcast_actor_update` so `sync_outbound` pushes `PUT /spell/slots` or `PUT /spell/pact-magic`.
- [x] 3.3 Update live `"dnd5e"` character rendering in `crates/atelier-app/src/main.rs`:
  - Rename `Actions, Spells & Features` to `Actions & Features`, exclude spell rows, and limit its `+ Custom` creator to `Attack` and `Feature`.
  - Simplify the live and Character Vault top bar to `Rests` (`Short Rest` / `Long Rest`), and reuse `Checks & Rolls`, `Actions & Features`, unified `Spellcasting`, `Defenses`, and `Inventory & Currency` inside Character Vault (omitting campaign-only targeting, contests, `+ Coins`, and `Transfer`).
  - Omit the raw `"spellcasting"` pack section from `render_pack_sections_subset` in both live `"dnd5e"` Characters tab and standalone Character Vault (keeping `dnd5e.json` unchanged).
  - Add the unified `Spellcasting` card (casting ability, misc bonus, derived Atk/DC, `Concentrating`, `+ Spell` with level `0..=9`, `+ Pact` when no Pact slots exist, level-grouped spells with remaining and inline-editable max standard and Pact slot counters directly inside each spell level header including slot-only and zero-max spell headers, no separate `Edit Slot Max` section, `Cast` / `Cast L{n}` upcast triggers, `Reset`, `?`, `×`, and collapsed default when character has no spells and no slots).
- [x] 3.4 Update existing `atelier-app` tests referencing `Actions, Spells & Features` or `Rests & Spell Slots` and add headless `egui` tests covering the unified `Spellcasting` card, collapsed non-caster state, `Actions & Features` exclusion of spells, auto-slot spend (exact standard -> Pact fallback -> exhausted refusal), explicit `Cast L{n}` upcast, and outbound `DdbSyncSnapshot` dirty detection for spent slots. Verify with `cargo test -p atelier-app`.

## 4. Final verification

- [x] 4.1 Run `cargo check --workspace --no-default-features`, `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, and `cargo build --workspace` with zero warnings and all tests passing.

## Workflow follow-up

- Run `/openspec-archive-change` after review to sync delta specs into `openspec/specs/` and archive this change.
- Commit, push, and open a PR onto `main`.
- Proceed to the follow-up OpenSpec change `dnd5e-character-identity-overhaul` (merging Character Identity into the top actor card).
