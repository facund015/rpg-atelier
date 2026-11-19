# Tasks

## 1. System-Agnostic Pool Dice Evaluator (`atelier-core`)

- [x] 1.1 Extend `crates/atelier-core/src/dice.rs` to parse and evaluate `pool(<inner_expr>; keep=<K>; exclude=<V>; effect)` with excluded-face handling, tie-breaking favoring smaller kept die sizes when `effect` is enabled, `effect_sides` (`d4` fallback), `excluded_count`, and clear `RollOutcome::summary()` formatting; verify with deterministic unit tests in `dice.rs` covering excluded faces (`1`s), tie-breaking, all-excluded fallback, and existing non-pool expressions.

## 2. Generalize System Pack Schema & Bundle Cortex Pack (`atelier-core`)

- [x] 2.1 Extend `crates/atelier-core/src/system_pack.rs` with `SceneDefaults`, `FieldKind::Die`, `FieldKind::DerivedText`, optional `PackField::pool_toggle_id`, `RollModeDef` in `PackManifest::roll_modes`, derived display evaluation (`int` + `text`), string-based roll mode selection, and `builtin_systems()` (`"dnd5e"`, `"cortex"`); update `crates/atelier-core/src/packs/dnd5e.json` with explicit `scene_defaults` (`square`, `5.0 ft`) and `roll_modes`, and verify all existing `dnd5e` unit tests pass.
- [x] 2.2 Author `crates/atelier-core/src/packs/cortex.json` and `crates/atelier-core/src/packs/cortex.rhai` (die-step sheet sections, inline `pool_toggle_id` bindings, manifest `roll_modes`, `scene_defaults` `none`/`1.0 zone`, `pool_summary` derived text, and roll actions) and register `"cortex"` in `builtin_pack`; verify with unit tests in `system_pack.rs` exercising derived summaries, `keep2`/`keep3` expressions, empty-pool error guard, and end-to-end `dice::evaluate_with_rng`.

## 3. System-Formatted SQLite Schema v5 & Required Selection (`atelier-core`)

- [x] 3.1 Update `CampaignStore::create(path, name, system_id)` in `crates/atelier-core/src/campaign.rs` to require a valid registered `system_id` (no silent default), bump `SCHEMA_VERSION` to `5`, store pack config in `system_config`, apply `pack.manifest.scene_defaults` to the default scene, dynamically create/sync `<system_id>_sheets` typed SQLite tables with identifier validation, and migrate v1–v4 DBs cleanly to v5; update existing test callers and verify with unit tests comparing `dnd5e` vs `cortex` SQLite tables/columns, invalid `system_id` rejection, and v4 -> v5 backfill.

## 4. Desktop Shell Integration (`atelier-app`)

- [x] 4.1 Update `crates/atelier-app/src/main.rs` GM Launcher (`Create Campaign`) with a mandatory unselected-by-default System Pack selector (`Option<String>`) disabling `Create Campaign` until selected and wired to `CampaignStore::create`, and render `FieldKind::Die`, inline `pool_toggle_id` checkboxes, `FieldKind::DerivedText`, and manifest-declared `pack.manifest.roll_modes` generically in the `Characters` drawer; verify with `atelier-app` unit tests covering mandatory system selection, `"cortex"` campaign creation, sheet updates, and pool rolls.

## 5. Verification & Vault Sync

- [x] 5.1 Run full verification (`cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `npx --offline @fission-ai/openspec validate --strict --all`) and confirm zero errors or warnings.

## Workflow follow-up

- Update `vault/00-Home.md` and archive `v0-2-system-pack-cortex` after user review and implementation completion.
