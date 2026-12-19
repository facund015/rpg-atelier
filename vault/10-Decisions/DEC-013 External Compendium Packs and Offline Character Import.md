---
id: DEC-013
type: decision
status: decided
tags:
  - decision
  - compendium
  - characters
  - multi-system
  - legal
related:
  - "[[_Decisions-MOC]]"
  - "[[DEC-008 System Pack Depth and Rollout]]"
  - "[[DEC-009 State Authority and Offline Drafts]]"
  - "[[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]]"
  - "[[REQ-001 Multi-System TTRPG Support]]"
  - "[[REQ-005 Zero Cloud Campaign Storage]]"
---

# DEC-013: External Compendium Packs, Offline Character Vault, and Character Import

## Choice
- **Single D&D Pack with Edition Setup Presets**: Keep `"dnd5e"` as one top-level system pack and expose `5e (2014)` and `5.5e (2024)` via declarative `setup` presets and `_config.edition`, matching the modular setup pattern used by `"cortex"` and `"pathfinder"`.
- **External JSON Compendium Packs (`rpg-atelier-source`)**:
  - Store all system content packs (classes, species/ancestries, backgrounds, items, equipment, spells, creatures/monsters, traits, and GM reference tables) exclusively in the separate private repository `rpg-atelier-source` as structured **JSON** files split by system, edition, source book, and category.
  - Keep `rpg-atelier` strictly system-agnostic and 100% free of third-party rules text or copyrighted content. `rpg-atelier` owns only the generic compendium schema, JSON Schema definition, local directory/archive loader, search/filter UI, and synthetic non-copyrighted test fixtures.
  - Validate the end-to-end compendium contract first using `dnd5e` (`2014`) core book packs (player handbook, monster manual, and GM guide categories) in `rpg-atelier-source`.
  - Use **snapshot-on-use** inside campaign SQLite databases: adding a compendium entry (item, creature, feature) into a campaign copies the resolved entry into campaign storage so players see active session data without needing the GM's local pack installed.
- **Standalone Offline Character Vault with Persistent Campaign Linking**:
  - Provide a profile-scoped local character vault inside the `Player / Co-GM` Launcher so players can create, edit, and organize characters offline per `system_id` and edition using loaded local compendium packs (with manual freeform fallback).
  - Support a **persistent link** between a local vault character and an owned campaign actor (`local_character_id` <-> `(campaign_id, actor_id)`), enforcing matching `system_id` and edition and routing push/pull updates through the GM authority and conflict resolution model in [[DEC-009 State Authority and Offline Drafts]].
- **D&D Beyond Character Import**:
  - Support importing characters from D&D Beyond via **Public character URL** (`character-service/v5`) and **local JSON file upload**, landing imported characters into the offline character vault with post-import review before saving or linking to a campaign. Zero-auth public URL and local `.json` import remain the baseline; opt-in, user-initiated sign-in via a temporary native WebView subprocess and OS keychain storage is additionally permitted per [[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]].
- **Phased Implementation Order (v0.3)**:
  1. `v0-3-dnd5e-edition-presets` — Add `5e (2014)` / `5.5e (2024)` setup presets to `"dnd5e"`.
  2. `v0-3-external-compendium-packs` — Build the system-agnostic JSON compendium schema, local loader, snapshot-on-use storage, and `rpg-atelier-source` pack contract.
  3. `v0-3-offline-character-vault` — Add the standalone offline character builder and persistent campaign actor link/sync.
  4. `v0-3-dndbeyond-importer` — Add D&D Beyond Public URL and local JSON import into the offline character vault.

## Rationale
- Using JSON reuses the already-installed `serde_json` dependency, aligns directly with pack manifests, SQLite `sheet_json`, and D&D Beyond payloads, handles deeply nested data (level tables, actions, spell lists) cleanly, and enables JSON Schema validation.
- Keeping all copyrighted game data in `rpg-atelier-source` enforces permanent legal and IP hygiene for the main repository while still enabling rich character creation and GM encounter prep locally without cloud servers.
- Persistently linking standalone offline characters to campaign actors lets players level up or build characters offline between sessions while preserving GM canonical state authority.
- Landing D&D Beyond imports into the offline character vault isolates external schema drift and lets players inspect and edit imported values before pushing them into a campaign.

## Rejected
- **Separate `"dnd55e"` top-level system ID**: Rejected in favor of declarative `setup` presets inside `"dnd5e"` for consistency with `"cortex"` and `"pathfinder"`.
- **TOML for external compendium files**: Rejected because deeply nested arrays of tables become verbose and harder to validate than JSON, and it would introduce an extra parsing dependency.
- **One-time decoupled copy for offline-to-campaign character mapping**: Rejected in favor of a persistent link supporting cross-session push/pull sync.
- **D&D Beyond background cookie scraping / browser extension proxy**: Rejected due to fragility and terms-of-service risk. Opt-in, user-initiated sign-in via a temporary native WebView subprocess and OS keychain storage is permitted separately under [[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]].
- **Exported PDF AcroForm parsing in initial v0.3 scope**: Deferred; Public URL and local JSON cover the initial workflow cleanly.
