# Design: D&D 5e (2014) and 5.5e (2024) Edition Setup Presets

## Context

`crates/atelier-core/src/system_pack.rs` already implements a full declarative modular `setup` engine (`PackSetupSpec`, `PackSetupPreset`, `PackOptionGroup`, `OptionSelection::Single`, and `assemble_pack`) used by `"cortex"` and `"pathfinder"`. The `"dnd5e"` pack (`crates/atelier-core/src/packs/dnd5e.json` and `dnd5e.rhai`) currently omits `setup`, so users cannot distinguish between `D&D 5e (2014)` and `D&D 5.5e (2024)` campaigns at creation time.

## Goals / Non-Goals

**Goals:**
- Reuse the existing `PackSetupSpec` machinery in `"dnd5e"` without adding special-case Rust code for D&D editions.
- Expose a required `Single` group `edition` (`"2014"` default, `"2024"` option) and one-click presets (`"5e_2014"` and `"55e_2024"`).
- Store `"edition": "2014"` or `"edition": "2024"` in the assembled manifest's `config` map so downstream features (compendium filtering, offline character vault, D&D Beyond importer) read `_config.edition` uniformly.
- Preserve 100% compatibility with existing `"dnd5e"` SQLite campaign databases (v4–v8), defaulting missing `_config.edition` to `"2014"` inside `dnd5e.rhai`.

**Non-Goals:**
- Splitting `"dnd5e"` into two separate top-level `system_id` values.
- Adding third-party rules text or compendium content to `dnd5e.json` or `dnd5e.rhai`.

## Decisions

1. **Single `"dnd5e"` pack with `setup.groups[edition]`**:
   - Update manifest display name from `"D&D 5e Starter"` to `"D&D 5e"`.
   - Define `setup.presets`: `D&D 5e (2014)` (`edition = ["2014"]`) and `D&D 5.5e (2024)` (`edition = ["2024"]`).
   - Define `setup.groups`: single-select group `id: "edition"` with options:
     - `"2014"` (`default: true`, `config: { "edition": "2014" }`, adding edition identity metadata section such as `race`, `background`, `class_name`, `inspiration`).
     - `"2024"` (`default: false`, `config: { "edition": "2024" }`, adding edition identity metadata section such as `species`, `background`, `class_name`, `heroic_inspiration`, `weapon_masteries`).
2. **SQLite sheet table compatibility**:
   - Existing `dnd5e_sheets` rows stored in v5–v8 campaigns already hold `manifest_json` in `system_config`, so reopening older campaigns uses their saved manifest untouched.
   - New campaigns assemble their `dnd5e_sheets` columns directly from the assembled manifest via existing `create_sheet_table_sql`.
3. **Launcher UI reuse**:
   - `crates/atelier-app/src/main.rs` already renders `System Modules` presets and radio buttons for any pack with `setup.is_some()`. Only display labels and tests referencing `"D&D 5e Starter"` need updating.

## Risks / Trade-offs

- **Risk**: Existing UI tests or assertions checking the literal string `"D&D 5e Starter"` or assuming `"dnd5e"` has no `setup` spec will fail until updated.
  - **Mitigation**: Update affected unit tests in `crates/atelier-core/src/system_pack.rs`, `campaign.rs`, and `crates/atelier-app/src/main.rs` in the same change.
- **Risk**: Downstream features inspecting `system_config` on pre-v0.3 `"dnd5e"` campaigns will find no `edition` key in `_config`.
  - **Mitigation**: Treat absent `_config.edition` as `"2014"` in helper utilities and `dnd5e.rhai`.
