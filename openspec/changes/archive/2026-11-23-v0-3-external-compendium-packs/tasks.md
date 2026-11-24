# Tasks

## 1. System-Agnostic Compendium Schema & Core Loader

- [x] 1.1 Add `schemas/compendium-pack.schema.json` defining the versioned external JSON compendium pack manifest (`pack.json`) and categorized entry files (`classes`, `species`, `backgrounds`, `items`, `spells`, `monsters`, `feats`, `traits`, `tables`), with zero copyrighted game text; verify the schema parses as valid JSON.
- [x] 1.2 Implement `crates/atelier-core/src/compendium.rs` with manifest/entry deserialization, local directory and `.zip` archive loading, OS-standard default compendiums directory (`default_compendiums_dir`), batch validation and copy-on-import (`import_compendium_sources`), duplicate-ID and schema-version validation, and `system_id` + `edition` + category + text search indexing; verify via unit tests using strictly synthetic fixtures (`cargo test -p atelier-core compendium`).

## 2. Campaign Snapshot-on-Use Storage & P2P Sync

- [x] 2.1 Add schema v9 migration and `compendium_snapshots` CRUD methods in `crates/atelier-core/src/campaign.rs` so referencing a compendium entry snapshots its full JSON payload inside the campaign SQLite database; verify v8-to-v9 migration and reopen persistence after removing the external pack with `cargo test -p atelier-core campaign`.
- [x] 2.2 Extend `crates/atelier-net` session messages so active campaign-referenced compendium snapshots replicate to connected players without transferring unreferenced local packs; verify with `cargo test -p atelier-net`.

## 3. Desktop Shell Compendium Manager & Browser

- [x] 3.1 Add background-threaded compendium import/reload/remove state, native multi-select folder/`.zip` file explorer pickers, and top-layer dimmed modal overlays for `Compendium Manager` plus searchable `Compendium Browser` filtered by active `system_id` and `edition` in `crates/atelier-app/src/main.rs`; verify UI state transitions, overlay stacking, search filtering, and `Add to Campaign` snapshot insertion with `cargo test -p atelier-app`.

## 4. Companion Source Repo Contract Verification & Workspace Checks

- [x] 4.1 Verify a minimal synthetic pack check and document the external JSON directory layout expected by `rpg-atelier-source` (`dnd5e` `2014` PHB/MM/DMG category files) without committing any game content into `rpg-atelier`; run `cargo clippy --workspace --all-targets -- -D warnings` and workspace tests.
