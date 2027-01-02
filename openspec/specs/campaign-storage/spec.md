# campaign-storage Specification

## Purpose

Provides local, cloudless campaign file creation, opening, schema initialization, and durable persistence of scenes, tokens, and session log entries on the host machine.

## Requirements

### Requirement: Create a new local campaign database
The system SHALL create a new campaign database file at a user-chosen path (`create` with pack defaults or `create_with_options` with an explicit `PackSelection`) only when supplied with a non-empty campaign name, valid registered system pack identifier, and valid module setup selection, formatting its initial schema metadata, resolved `system_config` (`manifest_json`, `script_src`), default scene settings, and typed `<system_id>_sheets` table strictly from the assembled system pack.

#### Scenario: Creating a campaign at a new path
- **WHEN** the user creates a campaign with a non-empty name, valid target file path, and `system_id = "dnd5e"`
- **THEN** the system initializes the local database tables, stores `"dnd5e"` metadata and `system_config`, initializes the default scene from the `"dnd5e"` pack defaults (`square`, `5.0 ft`), and creates a typed `dnd5e_sheets` SQLite table

#### Scenario: Creating a campaign with a non-default or modular system pack
- **WHEN** the user creates a campaign specifying `system_id = "cortex"` with default or custom `PackSelection` modules
- **THEN** the system persists `"cortex"` metadata and resolved `system_config` (`manifest_json` and `script_src`), formats default scene settings from the pack (`none`, `1.0 zone`), creates a typed `cortex_sheets` table matching only the assembled pack's `INTEGER` (`Int`/`Bool`/`Die`/toggles) and `TEXT` (`Text`/`Choice`/`TraitList` JSON) fields, and exposes that `system_config` on `load_snapshot` and reopen

#### Scenario: Rejecting an empty campaign name
- **WHEN** the user attempts to create a campaign with a blank name
- **THEN** the system rejects the operation with a validation error and does not create a campaign record

#### Scenario: Rejecting a missing, unknown, or invalidly configured system pack
- **WHEN** the user attempts to create a campaign with a blank/unknown `system_id` or invalid module selection
- **THEN** the system rejects the operation with a validation or setup error and does not create a campaign record

### Requirement: Open an existing local campaign database
The system SHALL open an existing campaign database file, validate its schema version, and load the campaign metadata and active scene state.

#### Scenario: Opening a valid campaign file
- **WHEN** the user opens a previously created campaign database file
- **THEN** the system loads the stored campaign metadata, scenes, tokens, and recent log entries

#### Scenario: Opening a corrupt or incompatible file
- **WHEN** the user opens a file that is not a valid campaign database
- **THEN** the system returns a clear storage error without modifying the file

### Requirement: Persist scenes, tokens, and session log entries locally
The system SHALL persist created scenes, token records, and dice or chat log entries so they survive application restarts without any cloud connection.

#### Scenario: Persisting log entries across reopen
- **WHEN** a dice roll or chat entry is recorded in an open campaign and the campaign is closed and reopened
- **THEN** the recorded entry is present in the loaded session log

### Requirement: Migrate existing v1 campaign databases safely
The system SHALL automatically migrate schema version 1 campaign databases to schema version 2 upon opening without losing existing campaign metadata, scenes, tokens, or log entries.

#### Scenario: Opening a schema v1 campaign database
- **WHEN** the user opens a campaign database created with schema version 1
- **THEN** the system upgrades the schema to version 2, preserves all existing rows, and applies default grid and asset columns

### Requirement: Persist content-addressed map assets locally
The system SHALL store imported map asset bytes keyed by content hash so duplicate assets are deduplicated locally and scenes reference their active map by hash.

#### Scenario: Importing identical map images twice
- **WHEN** the same image bytes are stored twice in the local campaign database
- **THEN** only one asset record is stored under that content hash and the active scene references it cleanly

### Requirement: Persist scene grid configuration and map reference
The system SHALL update and persist a scene's grid mode (`square`, `hex`, or `none`), cell size, grid offsets, scale unit settings, and map asset hash across restarts.

#### Scenario: Reopening after editing scene grid and map
- **WHEN** the user attaches a map image and updates grid settings on a scene, then closes and reopens the campaign
- **THEN** the reopened scene restores the attached map asset reference and all grid configuration values

### Requirement: Persist token creation, updates, movement, and deletion
The system SHALL create, update, move, and delete token records in local storage, clamping token `size` at `MIN_TOKEN_SIZE` (`0.05`) so small world-map markers and combat tokens alike survive application restarts.

#### Scenario: Persisting token lifecycle across reopen
- **WHEN** a token is created or updated with size `0.05`, moved to new coordinates, renamed, and another token is deleted before closing and reopening the campaign
- **THEN** the reopened campaign preserves the token at its `0.05` size and updated coordinates without the deleted token

### Requirement: Persist a campaign host key and migrate v2 databases to v3
The system SHALL generate and persist a 32-byte host secret key for each campaign and automatically upgrade schema version 1 and 2 databases to schema version 3 without losing existing campaign data.

#### Scenario: Creating a campaign generates a persistent host key
- **WHEN** the user creates a new campaign database
- **THEN** the system stores a valid 32-byte host secret key on the campaign record and preserves the exact same key when reopened

#### Scenario: Opening a schema v2 campaign database
- **WHEN** the user opens a campaign database created with schema version 2
- **THEN** the system upgrades the schema to version 3, generates a host secret key for the campaign, and preserves all existing scenes, assets, tokens, and log entries

### Requirement: Persist local saved campaign index and auto-generate campaign paths
The system SHALL generate a unique local SQLite campaign file path from a campaign name inside a managed user campaigns directory and maintain a local saved-campaigns index (name, file path, and last opened timestamp) deduplicated by file path and ordered newest-first.

#### Scenario: Generating unique local paths and indexing created campaigns
- **WHEN** the system derives a managed file path for a campaign name or saves a campaign entry
- **THEN** it produces a valid `.sqlite` path inside the managed campaigns folder without overwriting an existing file and persists the campaign entry newest-first without duplicates

#### Scenario: Updating and removing saved campaign bookmarks
- **WHEN** an existing campaign is reopened or removed from the saved campaigns list
- **THEN** reopening updates its name and timestamp in place while removing deletes only the bookmark entry and leaves the underlying campaign database file intact on disk

### Requirement: Persist campaign system pack selection and character actor sheets across v4 migration
The system SHALL persist each campaign's `system_id`, generic JSON character actor sheets (identifier, name, optional `owner_peer_id`, dynamic sheet data map, timestamps), and optional `actor_id` references on tokens, and SHALL migrate existing schema version 1, 2, and 3 databases cleanly to schema version 4.

#### Scenario: Migrating an existing v3 campaign and persisting linked actors
- **WHEN** a schema version 3 campaign is opened, an actor is created and assigned to a persistent player `PeerInfo.id`, and a token is linked to that actor
- **THEN** the database upgrades cleanly to schema version 4 without losing existing rows, and reopening the campaign preserves the `system_id`, actor sheet values, owner peer assignment, and token `actor_id` link

### Requirement: Format and synchronize system-typed actor tables across schema v5 migration
The system SHALL maintain a sanitized `<system_id>_sheets` SQLite table whose `INTEGER` and `TEXT` columns match the chosen pack's schema alongside `actors.sheet_json`, and SHALL migrate existing schema v1–v4 campaign databases cleanly to schema v5 while preserving existing `system_id`, campaign rows, and actor sheet values.

#### Scenario: Migrating an existing v4 campaign database to v5
- **WHEN** an existing schema version 4 campaign (`system_id = "dnd5e"`) with saved actors is opened
- **THEN** the database upgrades cleanly to schema version 5, creates `system_config` and `dnd5e_sheets`, and backfills all existing actors into `dnd5e_sheets` without data loss

### Requirement: Track monotonic actor revisions across schema v6 migration
The system SHALL store a monotonic integer `rev` (defaulting to `1`) on every actor record, increment `rev` atomically on every actor update, and migrate schema v1–v5 databases to schema v6 while preserving all existing actor records.

#### Scenario: Incrementing actor revision on sheet updates and migrating v5 databases to v6
- **WHEN** a schema version 5 campaign database with saved actors is opened and an existing actor sheet is updated
- **THEN** the database upgrades cleanly to schema version 6 with `rev = 1` on migrated rows, and each subsequent `update_actor` call increments the returned and persisted `rev` monotonically

### Requirement: Persist multiple typed campaign maps and active map selection across schema v7
The system SHALL store multiple `SceneRecord` maps per campaign with `map_kind` (`world` gridless or `zone` gridded), track `active_scene_id` in `campaigns`, clone imported map image files into the campaign's managed `<campaign>_maps` directory so deleting originals never breaks maps, support creating, renaming, switching, and deleting maps, and migrate schema v1–v6 databases to v7.

#### Scenario: Creating, switching, and deleting World and Zone maps across reopen and v6 migration
- **WHEN** a GM opens a schema v6 campaign, creates a gridless `World` map and a gridded `Zone` map with tokens (deleting the original source files afterward), switches the active map, renames one, deletes another, and reopens the database
- **THEN** the database upgrades cleanly to schema v7, cloned image files persist inside `<campaign>_maps`, and reopening restores all remaining maps, `map_kind` grid constraints, per-map tokens, and `active_scene_id`

### Requirement: Persist and restore per-map camera viewport across schema v8
The system SHALL store optional `camera_center_x`, `camera_center_y`, and `camera_zoom` values on each `SceneRecord` in SQLite (`scenes`), provide `update_scene_camera`, preserve `NULL` camera columns for unpositioned scenes, and migrate schema v1–v7 databases cleanly to schema v8.

#### Scenario: Persisting and migrating map viewport state to schema v8
- **WHEN** a schema v7 campaign database is opened, a map scene's camera center and zoom are updated via `update_scene_camera`, and the campaign is reopened
- **THEN** the database upgrades cleanly to schema v8, unedited migrated scenes retain `None` camera fields, and the edited scene restores its exact saved center and zoom

### Requirement: Persist campaign-scoped snapshots of referenced compendium entries
The system SHALL persist self-contained JSON snapshots of compendium entries added to or referenced by a campaign inside the campaign's SQLite database (with clean schema migration from prior versions) so campaigns reopen cleanly and connected players view active entries even when the originating external pack is absent or moved.

#### Scenario: Snapshotting a compendium entry into campaign storage across reopen
- **WHEN** a GM or authorized actor attaches an entry from a mounted local compendium pack to a campaign actor or encounter, unmounts the local pack, and reopens the campaign
- **THEN** the campaign database retains the full entry snapshot (ID, source pack metadata, category, name, and payload JSON) without broken references or data loss

### Requirement: Persist optional D&D Beyond campaign link across schema v14 migration
The system SHALL store an optional positive D&D Beyond campaign ID on the local campaign database (`campaigns.ddb_campaign_id`) and expose it on campaign metadata across schema version 14. Opening schema v1–v13 databases SHALL migrate cleanly to v14 with no linked campaign and no data loss. Linking or unlinking SHALL validate that any supplied ID is positive and representable as a signed 64-bit integer.

#### Scenario: Linking, unlinking, and reopening a campaign persists the D&D Beyond campaign ID
- **WHEN** a user links a campaign to ID `884201`, closes and reopens the database, then unlinks the campaign and reopens again
- **THEN** the first reopen restores `ddb_campaign_id = Some(884201)`, the second reopen restores `None`, and attempting to persist `0` returns a validation error without modifying stored state

#### Scenario: Migrating a schema v13 campaign database to schema v14
- **WHEN** a campaign database created with schema version 13 containing scenes, tokens, actors, and log entries is opened
- **THEN** the database upgrades cleanly to schema version 14, sets `ddb_campaign_id` to `None`, and preserves all existing campaign rows intact

### Requirement: Persist multi-map scenes and campaign map library across schema v15 migration
The system SHALL persist normalized `maps`, `scenes`, and `scene_maps` tables in SQLite schema v15, with independent per-placement grid calibration seeded from `MapRecord` defaults when placed. Opening schema v1–v14 databases (and earlier 7-column v15 `scene_maps` tables) SHALL migrate automatically without data loss or legacy single-map compatibility modes.

#### Scenario: Migrating a schema v14 single-map campaign to schema v15
- **WHEN** a schema v14 campaign containing a gridded map scene (with image asset, tokens, and saved camera) and an empty scene without an image is opened
- **THEN** the database upgrades to schema v15, converts the imaged scene into a `maps` entry plus a `(0, 0)` `scene_maps` placement at scale `1.0` with its migrated grid settings, leaves the blank scene with zero placements, and preserves all scene IDs, tokens, actors, logs, and camera positions

#### Scenario: Creating named multi-map scenes, placing independent map copies, and removing placements vs deleting maps
- **WHEN** a GM creates scenes such as `Tavern Hall` and `Lower Vault`, places the same map twice in `Tavern Hall` and once in `Lower Vault`, updates grid settings on one placed copy, removes that placement from `Tavern Hall`, and later deletes the map from the library
- **THEN** the grid calibration update applies only to the edited placement while sibling copies and the library `MapRecord` keep their defaults, removing the placement keeps the map in the library and in `Lower Vault`, and deleting the map removes its remaining placements while keeping both scenes and all tokens intact

### Requirement: Derive and reconcile character-derived campaign compendium snapshots
The system SHALL derive `campaign-characters` compendium snapshots from structured spells (`spells`), inventory items (`items`), features/traits (`feats`), and custom actions/attacks (`actions`) on player character actors (`actor_kind == "pc"`), excluding monsters, NPCs, and bare identity strings. Derived snapshots SHALL stay separate from external pack snapshots, merge duplicate PC entries by preferring richer fields, and auto-prune orphaned derived rows without altering non-derived snapshots.

#### Scenario: Extracting and deduplicating structured PC elements while excluding monsters and external collisions
- **WHEN** a campaign contains two PCs (one imported from D&D Beyond and one custom) that both carry `Arc Bolt` with different description lengths, a monster carrying `Marsh Breath`, and an external pack snapshot also named `Arc Bolt`
- **THEN** reconciliation stores one `campaign-characters` snapshot for `Arc Bolt` using the richer PC payload alongside the untouched external snapshot, publishes PC `spells`, `items`, `feats`, and `actions`, and omits `Marsh Breath` and bare class/species labels

#### Scenario: Refreshing and auto-pruning derived snapshots on PC edit, sync, or deletion
- **WHEN** a PC edits `Lantern Ward`, gains `Sunspire Cloak`, or is deleted so no remaining PC carries `Arc Bolt`
- **THEN** reconciliation updates `Lantern Ward`, adds `Sunspire Cloak`, removes only the orphaned `campaign-characters` snapshot for `Arc Bolt`, and leaves manual and external pack snapshots untouched

### Requirement: Persist delegated Co-GM peer IDs across schema v16 migration
The system SHALL persist Host-granted Co-GM peer IDs, last-known nicknames, and grant timestamps in SQLite schema v16 (`co_gms`). `CampaignStore` SHALL expose `grant_co_gm`, `revoke_co_gm`, and `list_co_gms`, reject blank or `"gm"` peer IDs, and migrate schema v1–v15 databases cleanly to v16 with zero initial Co-GMs.

#### Scenario: Granting, persisting, revoking Co-GMs, and rejecting invalid IDs
- **WHEN** the Host calls `grant_co_gm` for peer `peer-kestrel`, reopens the campaign database, attempts to grant `""` or `"gm"`, and later calls `revoke_co_gm` for `peer-kestrel`
- **THEN** the reopened database preserves `peer-kestrel` in `list_co_gms`, invalid IDs return validation errors without modifying `co_gms`, and revoking removes `peer-kestrel` permanently across reopen

#### Scenario: Migrating a schema v15 campaign database to schema v16
- **WHEN** an existing schema version 15 campaign database containing scenes, maps, tokens, actors, and logs is opened
- **THEN** the database upgrades cleanly to schema version 16 with an empty `co_gms` table and preserves all existing campaign rows intact

### Requirement: Persist per-scene Fog of War state across schema v17 migration
The system SHALL persist each scene's `SceneFogOfWar` JSON (`enabled`, `default_hidden`, and sanitized ordered `Rect`, `Polygon`, and `Brush` ops) in SQLite schema v17 (`scenes.fog_json`) with `CampaignStore::update_scene_fog`. Opening schema v1–v16 databases SHALL migrate cleanly to v17 with fog disabled by default and existing campaign data intact.

#### Scenario: Persisting and sanitizing fog geometry across campaign reopen
- **WHEN** a GM enables Fog of War on a scene such as `Sun Vault`, records `Rect`, `Polygon`, and `Brush` ops (including malformed non-finite coordinates or out-of-range radii), closes the campaign, and reopens it
- **THEN** storage sanitizes invalid coordinates/radii and enforces op/point bounds, and reopening restores the exact sanitized `enabled`, `default_hidden`, and ordered `ops` sequence on `Sun Vault`

#### Scenario: Migrating a schema v16 campaign database to schema v17
- **WHEN** an existing schema version 16 campaign database containing scenes, maps, tokens, actors, logs, and Co-GMs is opened
- **THEN** the database upgrades cleanly to schema version 17, initializes `fog_json` so every existing scene has fog disabled (`enabled: false`), and preserves all existing campaign rows intact

### Requirement: Persist per-scene AoE templates and freehand drawings across schema v18 migration
The system SHALL persist per-scene AoE templates and freehand drawings (next ID, sanitized templates, and sanitized strokes) in SQLite schema v18 (`scenes.overlays_json`) with `update_scene_overlays`, enforcing finite geometry, hex colors, stroke decimation, and bounds (`128` templates, `512` drawings, `1024` points per stroke). Opening v1–v17 databases SHALL migrate cleanly to v18 with empty overlays.

#### Scenario: Persisting and sanitizing templates and drawings across reopen
- **WHEN** a campaign saves `Circle`, `Cone`, `Line`, and `Square` templates plus freehand strokes (including non-finite points, invalid colors, or oversized counts/widths), closes, and reopens
- **THEN** storage sanitizes coordinates, clamps stroke widths and bounds, normalizes colors, and restores all valid templates and drawings with their `owner_peer_id` and `next_id` intact

#### Scenario: Migrating a schema v17 campaign database to schema v18
- **WHEN** an existing schema version 17 campaign database containing scenes, maps, fog, tokens, actors, logs, and Co-GMs is opened
- **THEN** the database upgrades cleanly to schema version 18, initializes `overlays_json` to empty overlays on every scene, and preserves all existing campaign rows intact
