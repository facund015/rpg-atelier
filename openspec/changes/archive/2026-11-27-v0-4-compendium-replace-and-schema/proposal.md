## Why

Re-importing an updated external compendium pack currently leaves stale packs or produces `duplicate compendium pack id` errors when the pack moved between a folder and a `.zip` archive or changed archive filename. Additionally, upcoming combat, creature token, inventory, and sheet integration features need standardized, optional structured `data` definitions in the system-agnostic pack schema.

## What Changes

- Replace existing installed compendium packs with matching `pack_id` on import across folders, `.zip` archives, renamed archives, and multi-pack archives (preserving non-overlapping packs from multi-pack archives cleanly).
- Track replaced pack IDs in `CompendiumImportReport` and surface updated counts in the UI import status message.
- Deduplicate identical `(system_id, edition, category, entry.id)` entries across distinct installed packs in `CompendiumRegistry::reload_from_dir`, preferring newer semver / file modification time while still rejecting duplicate IDs within the same pack.
- Extend `schemas/compendium-pack.schema.json` (backward-compatibly within `schema_version: 1`) with optional `$defs` for structured combat actions, creatures, spells, items, classes, subclasses, species, backgrounds, feats, traits, and tables.

## Impact

- Modified: `schemas/compendium-pack.schema.json`, `crates/atelier-core/src/compendium.rs`, `crates/atelier-app/src/main.rs` (`format_import_status`).
- External companion repository (`rpg-atelier-source`) gains full edition packs authored against the extended schema contract without introducing any third-party rules text into `rpg-atelier`.
