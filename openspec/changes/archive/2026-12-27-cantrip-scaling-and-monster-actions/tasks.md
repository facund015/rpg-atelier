# Tasks

## 1. Cantrip Character-Level Scaling (`atelier-core`)

- [x] 1.1 Add `UpcastMode::CharacterLevel` and `#[serde(alias = "level", alias = "character_level")]` on `UpcastLevelStep.slot_level` in `crates/atelier-core/src/combat.rs`, implement `parse_cantrip_scaling_text` (2014/2024 single-part and dual-part notes, skipping non-dice beam/range notes) and `resolve_cantrip_for_character_level`, wire dynamic resolution plus saved-`upcast_note` fallback into `extract_actor_actions`, and parse cantrip notes in `action_value_from_obj` (`crates/atelier-core/src/compendium.rs`); add synthetic unit tests covering levels 4/5/11/17/revert, single/dual-part/descriptive notes, and verify `cargo test -p atelier-core combat::` and `cargo test -p atelier-core compendium::`.
- [x] 1.2 Update `extract_at_higher_levels` in `crates/atelier-core/src/importers/dndbeyond.rs` to import `scaleType: "characterlevel"` on cantrips (`level == 0`, step levels `1..=20`) into `UpcastMode::CharacterLevel` while keeping slot upcasting disabled, preserving rules across `merge_dndbeyond_update` and `set_imported_character_edition`; update/add unit tests and verify `cargo test -p atelier-core dndbeyond::`.

## 2. Monster Spellcasting & Lair Actions (`atelier-core`)

- [x] 2.1 Implement structured extraction of monster `spellcasting` (including nested `innate`, `lists.slots` -> `spell_slot_*_max`, `cantrips`, `at_will`, `<N>_per_day` with `recharge: "Daily"`, `(level N version)` qualifiers, and description DC/attack fallback) and `lair_actions` (structured objects preserving full `description` for preview) in `build_creature_sheet_from_compendium`, add `enrich_creature_spells_from_compendium` (`crates/atelier-core/src/compendium.rs`), add `("lair_actions", "lair_action")` with raw-string fallback and active classification in `crates/atelier-core/src/combat.rs`, and add synthetic-fixture unit tests (`Shadow Archon`, `Cinder Drake`); verify `cargo test -p atelier-core`.

## 3. UI Wiring & Integration Verification (`atelier-app`)

- [x] 3.1 Wire `enrich_creature_spells_from_compendium` into `spawn_monster_from_compendium`, display concise `UpcastMode::CharacterLevel` tier badges (`Scales L5/11/17`) in `render_unified_spellcasting_card` and `format_upcast_scaling_summary` without offering slot upcasting on cantrips (`crates/atelier-app/src/main.rs`), and add headless UI/integration tests covering cantrip scaling on level-up (Campaign + Vault) and spawned monster spellcasting/lair action execution; verify `cargo test -p atelier-app`.
- [x] 3.2 Run `cargo test -p atelier-core`, `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, and `openspec validate "cantrip-scaling-and-monster-actions" --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Sync the `actions-and-combat-math`, `dndbeyond-importer`, and `monsters-and-token-hp` delta specs, archive the change with `openspec-archive-change`, and open a PR onto `main` closing #106.
