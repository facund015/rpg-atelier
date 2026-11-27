## 1. Compendium Replace-on-Import and Deduplication (`rpg-atelier`)
- [x] 1.1 Sync `main` and create feature branches in `rpg-atelier` and `rpg-atelier-source`
- [x] 1.2 Extend `schemas/compendium-pack.schema.json` with optional `$defs` for structured entries (`schema_version: 1`)
- [x] 1.3 Add `replaced: Vec<String>` to `CompendiumImportReport` and replace conflicting `pack_id`s across folders and `.zip`s in `crates/atelier-core/src/compendium.rs`
- [x] 1.4 Add cross-pack `(system_id, edition, category, entry.id)` deduplication in `CompendiumRegistry::reload_from_dir`
- [x] 1.5 Update `format_import_status` in `crates/atelier-app/src/main.rs`
- [x] 1.6 Add unit tests for folder/zip replacement, partial multi-pack zip preservation, and cross-pack entry dedup
- [x] 1.7 Verify `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`

## 2. Companion Repository Population & Verification (`rpg-atelier-source`)
- [x] 2.1 Write `rpg-atelier-source/scripts/SCHEMA_CONTRACT.md`
- [x] 2.2 Extract 2014 PHB, MM, DMG and 2024 PHB, MM, DMG deterministically via 6 parallel swarm workers
- [x] 2.3 Run unified pack audit and `validate_pack` across `rpg-atelier-source/packs/dnd5e`

## 3. Compendium Browser Dropdowns, Formatted Preview & Lazy Optimization (`rpg-atelier`)
- [x] 3.1 Add lazy byte-span / zip payload resolution (`resolve_entry_at` / `resolve_entry`) and lightweight search indexing in `crates/atelier-core/src/compendium.rs`
- [x] 3.2 Replace tab strips with System, D&D Edition (5e/5.5e), and Entry Type dropdowns, cache filtered rows, and virtualize list rendering with `ScrollArea::show_rows` in `crates/atelier-app/src/main.rs`
- [x] 3.3 Replace raw JSON preview with structured category formatters in `crates/atelier-app/src/main.rs`
- [x] 3.4 Add core and UI tests covering lazy resolution, edition/type dropdowns, formatted previews, and row virtualization
- [x] 3.5 Verify `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
