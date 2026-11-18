# Proposal

## Why

`DEC-008` requires validating non-d20 generality by implementing **Cortex** (`"cortex"`) as the second built-in system pack after D&D (`"dnd5e"`). Currently, core structs still retain d20 assumptions (`RollMode` hardcoding `Normal / Advantage / Disadvantage` in Rust, `CampaignStore::create` silently defaulting to `"dnd5e"` with a hardcoded `5.0 ft` square scene and unstructured `sheet_json`-only actor storage, and no required GM system picker), while `dice.rs` cannot evaluate pool-wide keep-highest, excluded faces, or unkept effect-die reporting.

## What Changes

- Require an explicit, known `system_id` when creating a new campaign (`CampaignStore::create(path, name, system_id)` and a mandatory unselected-by-default System Pack picker in the GM Launcher so `Create Campaign` stays disabled until chosen).
- Format the campaign `.sqlite` database (Schema v5) around the chosen `SystemPack`:
  - Persist pack metadata (`system_id`, `pack_name`, `pack_version`, `manifest_json`, `script_src`) in `system_config`.
  - Seed default scenes using the pack's `scene_defaults` (`square`, `5.0 ft` for `"dnd5e"`; `none`, `1.0 zone` for `"cortex"`).
  - Dynamically generate and synchronize a typed `<system_id>_sheets` SQLite table (`dnd5e_sheets` or `cortex_sheets`) whose columns derive strictly from `pack.manifest.sections`, keeping core Rust SQL logic system-agnostic (`DEC-008`) and preserving `actors.sheet_json` for P2P snapshots plus v1–v4 migration.
- Generalize `system_pack` manifests and sheet rendering to support:
  - `FieldKind::Die` (`None`, `d4`–`d12`), inline `pool_toggle_id` checkboxes, `FieldKind::DerivedText`, manifest `scene_defaults`, and manifest-declared `roll_modes` (`{ id, label }`), removing hardcoded `RollMode` UI coupling from `atelier-app`.
- Extend `atelier-core::dice` with system-agnostic pool evaluation (`pool(<dice>; keep=<K>; exclude=<V>; effect)`) supporting pool-wide keep-highest, excluded-face filtering, tie-breaking preserving larger unkept dice for effect size, and `d4`-fallback effect reporting.
- Bundle a built-in `"cortex"` system pack (`crates/atelier-core/src/packs/cortex.json` and `cortex.rhai`) using die-step fields, inline pool toggles, and manifest roll modes without documenting external game rules in the repository.

## Capabilities

### New Capabilities

<!-- None; builds on existing core capabilities. -->

### Modified Capabilities

- `system-packs`: Support die-step fields, inline pool-toggle bindings, derived text outputs, manifest `scene_defaults`, manifest-declared `roll_modes`, and bundle `"cortex"`.
- `dice-roller`: Support system-agnostic heterogeneous pool evaluation with pool-wide keep-highest, excluded-face tracking, and largest-remaining die reporting.
- `campaign-storage`: Require a valid `system_id` at campaign creation, store pack metadata (`system_config`), apply pack `scene_defaults`, generate and sync a typed `<system_id>_sheets` SQLite table, and migrate v1–v4 databases to schema v5.
- `desktop-shell`: Require GM System Pack selection before enabling `Create Campaign`, and render generic manifest-defined `FieldKind::Die`, pool toggles, `DerivedText`, and `roll_modes` in the Characters drawer.

## Impact

- `crates/atelier-core/src/dice.rs`: Pool expression parser/evaluator and `RollOutcome` summary formatting.
- `crates/atelier-core/src/system_pack.rs` & `crates/atelier-core/src/packs/{dnd5e.json,cortex.json,cortex.rhai}`: Manifest schema extensions (`Die`, `DerivedText`, `pool_toggle_id`, `roll_modes`, `scene_defaults`), `builtin_systems()` / `builtin_pack("cortex")`, and unit tests.
- `crates/atelier-core/src/campaign.rs`: Schema v5 (`system_config`, pack `scene_defaults`, dynamic `<system_id>_sheets` DDL & sync, required `system_id` on `CampaignStore::create`, and v1–v4 -> v5 migration).
- `crates/atelier-app/src/main.rs`: Mandatory GM Launcher system picker, generic roll-mode pills from `pack.manifest.roll_modes`, `FieldKind::Die` ComboBox, `pool_toggle_id` checkbox, and `DerivedText` rendering.
