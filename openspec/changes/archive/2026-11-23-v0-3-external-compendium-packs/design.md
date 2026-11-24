# Design: External Compendium Packs (`rpg-atelier` + `rpg-atelier-source`)

## Context

RPG Atelier must stay strictly free of copyrighted TTRPG rules, stat blocks, spell lists, and compendium content (`GEMINI.md` Legal & IP Hygiene) while enabling players and GMs to use rich system data locally without cloud storage (`REQ-005`). Structured game data lives in the companion private repository `rpg-atelier-source` as JSON files, starting with `dnd5e` (`2014`) core book catalogs (player handbook, monster manual, and GM guide categories).

## Goals / Non-Goals

**Goals:**
- Publish a versioned, system-agnostic JSON Schema (`schemas/compendium-pack.schema.json`) and Rust loader (`crates/atelier-core/src/compendium.rs`) using existing `serde_json`.
- Support importing either unpacked pack directories (single packs or multi-pack source trees like `rpg-atelier-source/packs/...`) or `.zip` archives by validating and copying them into a single OS-standard local compendium directory.
- Match packs cleanly against `system_id` and optional `edition` (e.g. `"dnd5e"` + `"2014"`).
- Snapshot referenced entries into campaign SQLite (`campaign_compendium_entries` table, schema v9 migration) so players without local packs still see items/creatures/features in active sessions.
- Validate `rpg-atelier` unit tests exclusively with synthetic, non-copyrighted fixtures.

**Non-Goals:**
- Storing any real game rules, spells, classes, monsters, or book content inside `rpg-atelier`.
- Hosting or downloading compendiums from a remote cloud server.
- Streaming entire multi-megabyte rulebooks over P2P (only active campaign-referenced snapshots sync).

## Decisions

1. **Pack Layout Contract (JSON)**:
   ```text
   <pack-root>/
     pack.json
     classes.json
     species.json
     backgrounds.json
     items.json
     spells.json
     monsters.json
     feats.json
     tables.json
   ```
   - `pack.json` declares `schema_version` (`1`), `id`, `name`, `system_id`, optional `edition` (`"2014"` / `"2024"`), optional `source` tag (e.g. `"core-phb"`, `"core-mm"`, `"core-dmg"`), and `categories` mapping category keys to relative JSON paths.
   - Each category file holds an array of `CompendiumEntry { id, name, category, tags, summary, data: serde_json::Value, sheet_patch: Option<serde_json::Map<String, Value>> }`.
   - `sheet_patch` (optional) gives declarative field/trait additions when applying an entry to a character sheet without hardcoding system logic in Rust.
2. **Local OS-Standard Compendium Directory & Registry**:
   - Store imported external pack folders and `.zip` archives directly inside the OS-standard local data directory (`~/Library/Application Support/rpg-atelier/compendiums` on macOS, `%LOCALAPPDATA%\rpg-atelier\compendiums` on Windows, and `$XDG_DATA_HOME/rpg-atelier/compendiums` or `~/.local/share/rpg-atelier/compendiums` on Linux) rather than tracking arbitrary user-managed mount paths.
   - Multi-selected folders or `.zip` archives (via native OS file explorer pickers or drag-and-drop) are validated and copied into that directory, and directory scanning plus `serde_json` indexing run on a background worker thread to keep the GPU UI thread responsive.
3. **Campaign Snapshot-on-Use (SQLite v9)**:
   - Add table `compendium_snapshots (id TEXT PRIMARY KEY, source_pack_id TEXT NOT NULL, category TEXT NOT NULL, name TEXT NOT NULL, payload_json TEXT NOT NULL, added_at INTEGER NOT NULL)` in `crates/atelier-core/src/campaign.rs`.
   - When a GM attaches a compendium item/creature/feature to an actor or encounter, upsert its snapshot row and broadcast the referenced snapshot alongside actor/session updates.
4. **Companion Repo (`rpg-atelier-source`) Boundary**:
   - Provide a small CLI/test validator or `cargo run` / `atelier-core` helper check (or documented JSON Schema check) so `rpg-atelier-source` can validate its `dnd5e` (`2014`) PHB/MM/DMG JSON packs against `schemas/compendium-pack.schema.json`.

## Risks / Trade-offs

- **Risk**: Large monster/spell catalogs (thousands of entries) could slow startup if parsed synchronously on the main thread.
  - **Mitigation**: Run directory/zip scanning and `serde_json` deserialization on a background worker thread and index entries in memory with lowercase name/tag search tokens.
- **Risk**: Accidental leakage of real game content into `rpg-atelier` fixtures or docs.
  - **Mitigation**: Enforce synthetic placeholder names (`"Example Class"`, `"Test Item"`) in all tests and keep `rpg-atelier-source` strictly external.
