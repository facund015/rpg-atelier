## 1. D&D Beyond Importer Upgrade
- [x] Extract `currencies`, `inventory` (with item defense modifiers and magic bonuses), weapon `sheet_attacks`, and `customActions` in `parse_dndbeyond_json`.
- [x] Extract `classSpells` and `spells` into `sheet_spells` with class casting stat resolution, `SheetAction::normalize_resolution()`, damage parts, and healing formulas.
- [x] Extract `actions`, level-filtered `classFeatures`, `racialTraits`, and `feats` into deduplicated `sheet_features` with limited uses and HTML-stripped descriptions.
- [x] Extract character `damage_resistances`, `damage_vulnerabilities`, and `damage_immunities`, and preserve all structured fields in `set_imported_character_edition`.
- [x] Add unit tests in `crates/atelier-core/src/importers/dndbeyond.rs` using synthetic JSON fixtures.

## 2. Responsive Two-Column Drawer & Import Preview UI
- [x] Allow `Panel::right("session_panel")` to resize cleanly up to `960.0 px` (`72%` of viewport width) and add `TWO_COL_DRAWER_MIN_WIDTH = 580.0`.
- [x] Add responsive 2-column rendering in `render_play_tab` (GM view) and `render_characters_tab` (sheet view) while preserving single-column layout below `580.0 px`.
- [x] Surface imported counts (attacks, spells, features, inventory, currency, defenses) in `render_dndbeyond_stat_preview`.
- [x] Add headless egui UI tests verifying narrow vs wide drawer layouts and stat preview counts.

## 3. Verification
- [x] Run `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `git diff --check`.
