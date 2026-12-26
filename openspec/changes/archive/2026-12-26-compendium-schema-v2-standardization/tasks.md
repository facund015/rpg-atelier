# Tasks

## 1. Schema v2 Contract & Strict Validation (`rpg-atelier`)

- [x] 1.1 Update `schemas/compendium-pack.schema.json` and `schemas/README.md` to `schema_version: 2` (`const: 2`) with canonical fields (`spell_level`, `activation`, `range`, `uses_max`, `recharge`, `upcast_scaling`, `upcast_note`, `"actions"` category, canonical `attack_type`/`save_ability`/`weapon_properties`, and symbolic formula tokens); verify JSON validity with `cargo test -p atelier-core embedded_schema`.
- [x] 1.2 Bump `COMPENDIUM_SCHEMA_VERSION = 2`, add `"actions"` to `STANDARD_CATEGORIES`, implement `validate_v2_entry` rejecting legacy v1 keys (`level` on spells, `casting_time`, `higher_levels`, `reach_or_range`, `uses` on actions, `charges` on items) in `crates/atelier-core/src/compendium.rs`, update v1 test fixtures to v2, and add rejection unit tests; verify `cargo check -p atelier-core`.

## 2. Canonical Normalizer, Dynamic Combat & Apply Pipeline (`atelier-core`)

- [x] 2.1 Add shared normalizers (`normalize_save_ability`, `normalize_activation`, `normalize_recharge`, `parse_uses_value`, `parse_higher_levels_text`), optional `attack_ability`/`attack_bonus_misc` on `SheetAction`, symbolic formula token resolution (`str_mod`, `dex_mod`, `finesse_mod`, `spell_mod`, `prof_bonus`), Long Rest `"Daily"`/`"Day"` resets, and PF2e AC/DC fallbacks (`derived.ac_total`/`ac`, `spell_dc`/`class_dc`) in `crates/atelier-core/src/combat.rs`; verify with unit tests via `cargo test -p atelier-core combat::`.
- [x] 2.2 Standardize `apply_entry_to_sheet`, `action_value_from_obj`, `populate_structured_sheet_actions_from_entry`, `inventory_item_from_compendium`, `derive_campaign_compendium_snapshots`, and `build_creature_sheet_from_compendium` in `crates/atelier-core/src/{compendium,inventory}.rs` (lowercase category + `"features"`, drop `spell_notes`/`inventory_notes` and base-sheet item `merge_defense_strings`, weapon finesse/thrown/magic bonuses + `"Action"` activation, item charge trackers, `*_spell` wand/staff/rod/scroll effects, scoped sub-effects preserving `external_ref`/`uses_remaining`, edition-safe species/class/background apply, Title Case item `category`/float `cost`/`attunement_requirement`, v2 derived snapshots without baked PC spell bonuses); verify `cargo test -p atelier-core compendium::` and `inventory::`.
- [x] 2.3 Upgrade `enrich_character_from_compendium` to v2 fields, fix `is_ddb_managed_action` (`"ddb:"` -> `"ddb_"`), and include `spell_misc_bonus` in baked D&D Beyond spell bonuses (or omit static overrides for primary casting ability) in `crates/atelier-core/src/importers/dndbeyond.rs`; add unit tests and verify `cargo test -p atelier-core`.

## 3. Desktop UI Previews, Spell Grouping & Vault Parity (`atelier-app`)

- [x] 3.1 Update `render_compendium_entry_preview` in `crates/atelier-app/src/main.rs` to render canonical v2 keys (with safe fallback for pre-v2 saved SQLite snapshots), show feat `effects` alongside `description`, add dedicated `"traits"` and `"actions"` preview renderers, and format `damage_parts`/`upcast_scaling`; verify `cargo check -p atelier-app`.
- [x] 3.2 Update `crates/atelier-app/src/main.rs` to group `spell_level: None` under `"Other Spells"` (never `"Cantrips"`), fix 2014 vs 2024 species detection and display `subclass`, align `add_compendium_entry_to_selected_character` writable-actor fallback with browser button visibility, and pass `actor_roll_mode_id` in `execute_vault_action`; update test fixtures to v2, add headless UI tests, and verify `cargo test -p atelier-app`.

## 4. External Pack Standardization (`rpg-atelier-source`)

- [x] 4.1 On a dedicated branch in `/Users/facundovecchi/Repos/rpg-atelier-source`, create and run deterministic `scripts/standardize-packs.mjs` across all 7 `packs/dnd5e/**` packs to upgrade to `schema_version: 2` (fixing 91 `"ring"` items, the 2024 pact-magic caster class, spell upcasting/symbolic formulas/saves/damage, item `uses_max`/`recharge`/`weapon_properties`/`effects`, feat/trait effects, and monster action normalization), and update `scripts/SCHEMA_CONTRACT.md`; verify `git diff --stat` covers expected packs only.
- [x] 4.2 Fix root extraction bugs and hardcoded Windows `C:/` paths in `scripts/extract-*.mjs` and upgrade `scripts/audit-all-packs.mjs` to enforce strict `schema_version: 2`, canonical enums, and zero deprecated keys; verify `node /Users/facundovecchi/Repos/rpg-atelier-source/scripts/audit-all-packs.mjs` exits 0.

## 5. Cross-Repo Full Verification

- [x] 5.1 Run `cargo run -p atelier-core --example validate_pack -- /Users/facundovecchi/Repos/rpg-atelier-source/packs`, `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, `cargo build --workspace`, `node /Users/facundovecchi/Repos/rpg-atelier-source/scripts/audit-all-packs.mjs`, and `openspec validate "compendium-schema-v2-standardization" --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Sync delta specs into main specs, archive the change with `openspec-archive-change`, and open coordinated PRs in `rpg-atelier` and `rpg-atelier-source`.
