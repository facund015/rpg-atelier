# Proposal

## Why

Players and GMs need structured access to RPG system catalogs (classes, species/ancestries, backgrounds, items, spells, creatures/monsters, and GM tables) directly inside RPG Atelier, while keeping the main repository strictly free of third-party copyrighted rules and content. Defining a system-agnostic external JSON compendium contract lets users load content packs maintained separately in `rpg-atelier-source` without any cloud service or hardcoded system content in `rpg-atelier`.

## What Changes

- Define a system-agnostic JSON compendium pack format (`pack.json` manifest + categorized JSON entry files) and publish its JSON Schema in `rpg-atelier` so external repositories (starting with `rpg-atelier-source` for `dnd5e` `2014` core book categories) can author and validate content packs cleanly.
- Add a local compendium registry and loader in `atelier-core` that mounts local directories or `.zip` archives, validates pack manifests, indexes entries by `system_id`, optional `edition` tag, `category`, and search text, and caches pack references per local installation without cloud dependencies.
- Add campaign-scoped **snapshot-on-use** persistence in SQLite (`campaign.rs`) so referencing or spawning a compendium entry (such as an item, spell, feature, or creature stat template) inside a campaign stores a self-contained copy in the campaign database and syncs it to connected players who do not have the GM's local pack installed.
- Add a Compendium Manager and in-app Compendium Browser/Picker UI in `atelier-app` allowing GMs and players to mount local pack folders, filter by system/edition/category, inspect entries, and insert snapshots into campaign actors or encounters.
- Keep zero third-party rules text or copyrighted content in `rpg-atelier`; all tests use minimal synthetic fixtures.

## Capabilities

### New Capabilities
- `compendium-packs`: System-agnostic external JSON compendium schema, local directory/archive loading, system and edition filtering, full-text/category indexing, and strict IP isolation from the core repository.

### Modified Capabilities
- `campaign-storage`: Persist campaign-scoped snapshots of compendium entries copied on use so reopened campaigns and connected players never break when external pack files move or are absent.
- `desktop-shell`: Provide local compendium pack management (mount/reload/remove folder or archive) and an in-app compendium search/picker drawer for GMs and players.

## Impact

- New module `crates/atelier-core/src/compendium.rs` and JSON Schema file (e.g. `schemas/compendium-pack.schema.json`)
- `crates/atelier-core/src/campaign.rs` (schema migration adding campaign compendium snapshot storage)
- `crates/atelier-net/src/protocol.rs` / `session.rs` (syncing active campaign-scoped entry snapshots when referenced by actors/encounters)
- `crates/atelier-app/src/main.rs` (Compendium Manager modal and searchable picker UI)
- Companion private repository `../rpg-atelier-source` (structured externally against the published JSON Schema; not committed to `rpg-atelier`)
