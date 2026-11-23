# Tasks

## 1. Declarative Edition Setup in `dnd5e` System Pack

- [x] 1.1 Update `crates/atelier-core/src/packs/dnd5e.json` to rename the pack label to `"D&D 5e"` and add a `setup` specification with `edition` single-select options (`"2014"` default, `"2024"`), named presets (`5e_2014` and `55e_2024`), `_config.edition` keys, and edition-specific identity fields; verify `cargo test -p atelier-core system_pack` passes with unit tests covering default selection, both presets, and invalid setup rejection.
- [x] 1.2 Update `crates/atelier-core/src/packs/dnd5e.rhai` to read `_config.edition` (defaulting missing keys to `"2014"`) cleanly across derived fields and roll actions; verify via unit tests in `crates/atelier-core/src/system_pack.rs` evaluating both `"2014"` and `"2024"` assembled packs plus legacy sheets without `_config.edition`.

## 2. Campaign Storage Backward Compatibility & Desktop Shell UI

- [x] 2.1 Verify existing v4–v8 `"dnd5e"` SQLite campaign migrations and new `"dnd5e"` campaign creation with `"2014"` and `"2024"` presets persist and restore `_config.edition` in `crates/atelier-core/src/campaign.rs`; verify with `cargo test -p atelier-core campaign`.
- [x] 2.2 Verify the Launcher `Campaign Workspace` renders `"D&D 5e"` and its `5e (2014)` / `5.5e (2024)` presets cleanly through the shared `System Modules` controls in `crates/atelier-app/src/main.rs`, updating any assertions referencing `"D&D 5e Starter"`; verify with `cargo test -p atelier-app`.

## 3. Workspace Verification

- [x] 3.1 Run `cargo clippy --workspace --all-targets -- -D warnings` and workspace unit tests, confirming zero warnings and all pack, campaign, and UI tests pass.
