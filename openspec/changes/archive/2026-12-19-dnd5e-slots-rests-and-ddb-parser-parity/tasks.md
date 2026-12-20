# Tasks

## 1. Built-In D&D 5e Pack Slots and Derived Summary (`atelier-core`)

- [x] 1.1 Bump `crates/atelier-core/src/packs/dnd5e.json` to `version: "0.4.0"`, add `spell_slot_1_used`/`max` through `spell_slot_9_used`/`max`, `pact_slot_level`, `pact_slot_used`, `pact_slot_max`, and derived `spell_slots_summary`, and compute `spell_slots_summary` in `crates/atelier-core/src/packs/dnd5e.rhai`; verify with unit tests in `system_pack.rs` and `campaign.rs` confirming slot summary evaluation and automatic refresh of legacy campaigns and vault characters.

## 2. External Action References, Spell Metadata, and Rest Logic (`atelier-core`)

- [x] 2.1 Add `ExternalActionRef { id: i64, entity_type_id: i64 }` and optional serde-defaulted fields (`external_ref`, `spell_level`, `prepared`, `ritual`, `concentration`) to `SheetAction`, update `parse_action_entry`, and implement `RestKind`, `RestSummary`, and `apply_dnd5e_rest` in `crates/atelier-core/src/combat.rs`; verify with unit tests covering round-trip serialization, legacy JSON compatibility, Short Rest, Long Rest (`"2014"` vs `"2024"` hit dice), and leaving `"None"` recharge counters unchanged.

## 3. D&D Beyond v5 Parser Parity and Edition Accuracy (`atelier-core`)

- [x] 3.1 Fix `definition_is_2024` (stop classifying `isLegacy == Some(false)` as 2024), update `format_reset_type` to map `4` to `"None"`, and populate `spellcasting_ability`, `spell_misc_bonus`, spell slots (levels 1–9), and Pact Magic slots in `crates/atelier-core/src/importers/dndbeyond.rs` (preserving clamped `*_used` counts in `merge_dndbeyond_update` and slot/pact keys in `set_imported_character_edition`); verify with synthetic unit tests covering non-legacy 2014 supplements, caster slot extraction, merge clamping, and edition switching.
- [x] 3.2 Extract `external_ref`, `spell_level`, `prepared`, `ritual`, `concentration`, per-spell `limitedUse`, and non-weapon charged item `limitedUse` (`ddb_itemuse_*`) in `crates/atelier-core/src/importers/dndbeyond.rs`; verify with synthetic unit tests covering spells, actions, charged items, and `"None"` recharge tags.
- [x] 3.3 Resolve `statId`-backed numeric modifiers and extend `characterValues` handling (`typeId` `4`/`5`, `12`/`13`, `23`/`24`/`25`, `39`/`40`/`41`, `42`/`43`, `45`/`46`) in `crates/atelier-core/src/importers/dndbeyond.rs`; verify with synthetic unit tests covering resolved bonuses, overrides, and non-fatal warnings for unrepresentable overrides.

## 4. Optional Local Compendium Enrichment (`atelier-core`)

- [x] 4.1 Add `enrich_character_from_compendium(character: &mut LocalCharacter, registry: &CompendiumRegistry) -> usize` in `crates/atelier-core/src/importers/dndbeyond.rs` matching loaded `"dnd5e"` packs by edition, category, and normalized name/slug without overwriting DDB IDs, `external_ref`, or computed bonuses; verify with synthetic unit tests covering enrichment hits, non-overwrite invariants, and empty registry no-op.

## 5. Spell Slot Tracker, Rest Controls, Metadata Badges, and Enrichment UI (`atelier-app`)

- [x] 5.1 Add a compact Spell & Pact Slot tracker (only showing levels with `max > 0`), **Short Rest** and **Long Rest** buttons calling `apply_dnd5e_rest`, spell metadata tags (`Lv N`, `Prep`, `Ritual`, `Conc`) on `sheet_spells` cards, and `enrich_character_from_compendium` invocation in `set_dndbeyond_review` inside `crates/atelier-app/src/main.rs`; verify with headless UI/app tests covering slot spend/restore, short/long rests, badge display, and enrichment no-op/hit.

## 6. Workspace Verification

- [x] 6.1 Run `cargo test --workspace` and confirm all unit and UI tests pass with zero warnings or errors.

## Workflow follow-up

- Sync delta specs to `openspec/specs/` and archive `dnd5e-slots-rests-and-ddb-parser-parity` after implementation and review pass (`openspec-archive-change`).
- Commit, push `feat/ddb-phase2-slots-rests-parser-parity`, and open a pull request onto `main`.
