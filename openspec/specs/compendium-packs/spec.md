# compendium-packs Specification

## Purpose

Defines the system-agnostic external JSON compendium pack schema, OS-standard local pack library storage and import pipeline, and offline filtering and search without storing third-party game rules in the repository.

## Requirements

### Requirement: Define a system-agnostic external JSON compendium pack schema
The system SHALL define a versioned JSON Schema and data model for external compendium packs (`pack.json` manifest plus categorized JSON entry files) keyed by `system_id`, optional `edition`, and `category` without storing third-party rules text in `rpg-atelier`.

#### Scenario: Validating a well-formed external JSON compendium pack
- **WHEN** a local directory or archive containing a valid `pack.json` manifest and synthetic JSON category files is loaded
- **THEN** the loader validates required manifest fields and entry IDs, indexes every entry under its declared `system_id`, `edition`, and `category`, and reports zero validation errors

#### Scenario: Rejecting malformed or incompatible external compendium packs
- **WHEN** a pack manifest is missing required fields, declares an unsupported schema version, or contains duplicate entry IDs or malformed JSON
- **THEN** the loader rejects the invalid pack with a structured error naming the offending file without crashing or corrupting previously loaded packs

### Requirement: Import, filter, and search local external compendium packs offline
The system SHALL copy validated external compendium folders and `.zip` archives into a single OS-standard local compendiums directory without cloud storage, filter indexed entries by `system_id`, optional `edition`, and `category`, and support fast case-insensitive name and tag search.

#### Scenario: Importing local packs into the default OS directory and filtering entries
- **WHEN** a user selects one or more local compendium folders or `.zip` archives containing packs for `dnd5e` (`2014`) and another system, then queries entries while a `dnd5e` (`2014`) campaign or offline character is active
- **THEN** the loader copies the validated packs into the OS-standard compendiums directory (`Library/Application Support/rpg-atelier/compendiums` on macOS, `%LOCALAPPDATA%\rpg-atelier\compendiums` on Windows, or `$XDG_DATA_HOME/rpg-atelier/compendiums` / `~/.local/share/rpg-atelier/compendiums` on Linux), retains them even if the original source folders are removed, and returns only entries matching `system_id = "dnd5e"` and compatible edition tags matching the search query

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

### Requirement: Support comma-separated multi-edition pack manifests
When `CompendiumManifest.edition` specifies a comma-separated list of edition tags (such as `"2014, 2024"`), `CompendiumRegistry` SHALL match queries targeting any listed edition, record each edition token individually in `CompendiumItemStatus.editions`, and present the entry once when no edition filter is selected.

#### Scenario: Querying a shared multi-edition pack across edition filters
- **WHEN** a pack manifest declares `"edition": "2014, 2024"` for shared entries
- **THEN** filtering by `"2014"`, `"2024"`, or unfiltered all-editions returns each shared entry once, while unrelated editions exclude it

### Requirement: Enforce schema_version 2 canonical payload schemas in compendium-pack.schema.json
`schemas/compendium-pack.schema.json` SHALL require `schema_version: 2` and define canonical v2 `$defs` for structured payloads (`spell_level`, `activation`, `range`, `uses_max`, `recharge`, `upcast_scaling`, `upcast_note`, canonical `attack_type`/`save_ability`/`weapon_properties`, symbolic formula tokens, and `"actions"` category). The loader SHALL reject `schema_version: 1` manifests and deprecated legacy keys with actionable validation errors.

#### Scenario: Loading a valid schema_version 2 structured compendium pack
- **WHEN** a folder or `.zip` pack declares `schema_version: 2` with canonical v2 fields (`spell_level`, `activation`, `range`, `uses_max`, `recharge`, `upcast_scaling`, `upcast_note`, and `"actions"` entries)
- **THEN** validation succeeds and indexes every entry cleanly with zero errors

#### Scenario: Rejecting a legacy schema_version 1 pack or deprecated keys
- **WHEN** a pack declares `schema_version: 1` or uses deprecated v1 keys (`level` on spells, `casting_time`, `higher_levels`, `reach_or_range`, or `uses` on action entries)
- **THEN** the loader rejects the pack with an actionable error naming the manifest or offending entry key without crashing or corrupting installed packs

### Requirement: Lazy on-demand entry payload loading and virtualized dropdown filtering in Compendium Browser
`CompendiumRegistry::reload_from_dir` SHALL index entry metadata and byte locators without retaining full entry payloads (`data` and `sheet_patch`) in RAM, resolving the full entry payload on demand only for the active selected entry or copy action. The Compendium Browser SHALL provide dropdown filters for System, edition (5e / 5.5e when `"dnd5e"` is active), and Entry Type, virtualize rendered entry rows to only visible rows, format structured entry previews with inline/block Markdown and full-width tables, hide empty property cards, and avoid duplicating structured feature lists already represented by structured fields.

#### Scenario: Filtering and previewing large compendium packs without stalling UI frames
- **WHEN** packs containing thousands of entries across multiple editions and categories are loaded and opened in the Compendium Browser
- **THEN** the browser renders System, Edition (for `"dnd5e"`), and Entry Type dropdowns, caches query results across frames, renders only visible list rows via virtualized scrolling, resolves full `data` lazily only for the currently previewed entry, and formats the preview as structured fields with styled Markdown prose and full-width tables rather than raw JSON text
