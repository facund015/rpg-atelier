## Context

`import_compendium_sources` installs compendium packs into `<compendiums_dir>/<system_id>/<pack_id>/` for directories and `<compendiums_dir>/<system_id>/<archive_name>.zip` (or `_multi/`) for archives. Previously, overwriting only occurred when the destination path matched verbatim; importing an updated `.zip` under a new filename, replacing a `.zip` with an unpacked folder (or vice versa), or updating one pack from a multi-pack archive triggered `DuplicatePackId` errors on reload.

## Goals / Non-Goals

- **Goals**:
  - Guarantee importing an updated source replaces every previously installed pack sharing an incoming `pack_id`.
  - Keep non-overlapping packs from an existing multi-pack `.zip` intact if only a subset of its packs is replaced.
  - Ensure `CompendiumRegistry::reload_from_dir` never surfaces duplicate entries for the same `(system_id, edition, category, entry.id)` across packs.
  - Define optional structured `$defs` in `schemas/compendium-pack.schema.json` under `schema_version: 1` with `additionalProperties: true`.
- **Non-Goals**:
  - Breaking `schema_version: 1` compatibility or rejecting freeform entries.
  - Implementing token rendering, combat math, or inventory UI in this change.

## Decisions

- **Conflict resolution on import**: Before finalizing a directory or `.zip` copy into `dest_root`, compute `incoming_pack_ids`. Scan existing depth-1/depth-2 installed items in `dest_root`; for any item whose loaded manifests overlap `incoming_pack_ids`, either remove the conflicting pack directory/zip cleanly or, for a partially overlapping multi-pack `.zip`, materialize the non-overlapping packs first into `dest_root/<bucket>/<pack_id>/` via atomic staging before removing the old archive.
- **Registry cross-pack entry dedup**: Key entries by normalized `(system_id, edition.unwrap_or(""), category, entry.id)`. Prefer `(parse_semver_tuple(version), modified_time)` so newer releases cleanly replace older entries across distinct packs if manually copied into `dest_root`. Single-pack validation still rejects duplicate `entry.id` values with `CompendiumError::DuplicateEntryId`.
- **Schema `$defs`**: Keep `CompendiumEntry.data` accepting any object while adding documented optional sub-schemas (`DamagePart`, `ActionEntry`, `CreatureData`, `SpellData`, `ItemData`, `ClassData`, `SubclassData`, `SpeciesData`, `BackgroundData`, `FeatData`, `TraitData`, `TableData`).
