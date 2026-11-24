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
