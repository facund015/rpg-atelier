## ADDED Requirements

### Requirement: Replace matching packs cleanly when importing updated compendium sources
The system SHALL replace any previously installed compendium pack whose `pack_id` matches a pack in an imported folder or `.zip` archive across folders, renamed `.zip` files, folder/archive format switches, and partial multi-pack archives without creating duplicate packs or deleting unrelated packs, and SHALL report replaced pack IDs in `CompendiumImportReport`.

#### Scenario: Updating an existing pack via a renamed zip or folder switch
- **WHEN** an installed pack with a given `pack_id` exists in the local compendiums directory and the user imports an updated source containing the same `pack_id` (via the same folder, a `.zip` with a different filename, or switching between folder and `.zip`)
- **THEN** the old conflicting pack source is replaced by the new pack without duplicate pack ID errors, non-overlapping packs remain intact (including remaining packs unpacked from a partially replaced multi-pack `.zip`), and `CompendiumImportReport.replaced` lists the updated `pack_id`

### Requirement: Deduplicate identical entry keys across distinct packs in CompendiumRegistry
When `CompendiumRegistry::reload_from_dir` loads multiple distinct valid packs that define the same `(system_id, edition, category, entry.id)`, the registry SHALL retain a single active entry preferring the higher semantic version (and newer modification timestamp on tie), while continuing to reject duplicate `entry.id` entries within a single pack.

#### Scenario: Preferring the newer version when two distinct packs share an entry key
- **WHEN** two distinct packs with different `pack_id`s define entries with identical `(system_id, edition, category, entry.id)`
- **THEN** `CompendiumRegistry` exposes only the entry from the pack with the higher semantic version (or newer file timestamp on equal version) in `entries()`, `query()`, and `total_entries()`

### Requirement: Document optional structured payload schemas in compendium-pack.schema.json
`schemas/compendium-pack.schema.json` SHALL remain compatible with `schema_version: 1` while defining optional system-agnostic `$defs` for structured actions, damage parts, creatures, spells, items, classes, subclasses, species, backgrounds, feats, traits, and tables inside `CompendiumEntry.data`.

#### Scenario: Preserving backward compatibility while documenting structured payloads
- **WHEN** an existing minimal `schema_version: 1` pack or a rich structured pack is loaded
- **THEN** both pass validation without requiring migration of `schema_version`

### Requirement: Lazy on-demand entry payload loading and virtualized dropdown filtering in Compendium Browser
`CompendiumRegistry::reload_from_dir` SHALL index entry metadata and byte locators without retaining full entry payloads (`data` and `sheet_patch`) in RAM, resolving the full entry payload on demand only for the active selected entry or copy action. The Compendium Browser SHALL provide dropdown filters for System, edition (5e / 5.5e when `"dnd5e"` is active), and Entry Type, virtualize rendered entry rows to only visible rows, and format structured entry previews instead of dumping raw JSON.

#### Scenario: Filtering and previewing large compendium packs without stalling UI frames
- **WHEN** packs containing thousands of entries across multiple editions and categories are loaded and opened in the Compendium Browser
- **THEN** the browser renders System, Edition (for `"dnd5e"`), and Entry Type dropdowns, caches query results across frames, renders only visible list rows via virtualized scrolling, resolves full `data` lazily only for the currently previewed entry, and formats the preview as structured fields rather than raw JSON text
