# Proposal

## Why

Tracked in GitHub issue #95 (`DEC-016`, resolving `OPEN-008`), fetching and linking the entire external D&D Beyond source catalog is impractical and brittle. Automatically deriving campaign `compendium_snapshots` directly from the player characters present in each campaign (both D&D Beyond imports and custom characters) gives every connected player shared local access to required entries without cloud storage (`REQ-005`) or external compendium packs.

## What Changes

- Add a pure extractor (`derive_campaign_compendium_snapshots`) and transactional reconciler (`CampaignStore::reconcile_character_compendium_snapshots`) in `atelier-core` (no SQLite schema bump) publishing derived entries under `source_pack_id = "campaign-characters"`.
- Extract structured player-character elements only: spells (`spells`), inventory items (`items`), features/traits (`feats`), and custom actions/attacks (`actions`). Skip bare identity labels (`class`, `species`, `background`) and unnamed/blank entries.
- Restrict extraction strictly to player character actors (`extract_actor_kind(&actor.sheet_json) == "pc"`), excluding GM monsters and NPCs so secret enemy abilities and items never leak to players.
- Keep character-derived snapshots completely separate from external pack snapshots (both may coexist; never overwrite or suppress external pack snapshots). Deduplicate across campaign PCs by `(category, normalized_name)`, merging and preferring the richer description and structured fields when multiple PCs share an entry.
- Automatically reconcile on campaign open and after every GM-authoritative PC mutation (local create/edit/vault import/D&D Beyond sync/delete, remote player create/update/draft fast-forward, and GM conflict accept/merge). Diff semantically to avoid spurious writes, upsert changed/new entries, auto-prune orphaned `campaign-characters` snapshots no longer present on any PC, and broadcast exact upserts/deletions over P2P.
- Label character-derived snapshots clearly as `Character-derived` in the Compendium Browser list and preview header (searchable by `"character-derived"`), hide manual `Remove` on auto-managed derived entries with an `"Auto-synced from campaign PCs"` note, and add `"actions"` category support to `is_entry_applicable_to_character`, `apply_entry_to_sheet`, and `compendium_category_display_label`.

### Out of Scope

- Scraping or bulk-linking external D&D Beyond catalogs.
- Deriving bare identity strings (class, species, ancestry, background names) without structured payloads.
- Publishing entries from `monster` or `npc` actors.
- SQLite schema version bump or P2P wire format breaking changes.
- Overwriting or hiding matching snapshots imported from external `rpg-atelier-source` packs.

## Capabilities

### New Capabilities

### Modified Capabilities

- `campaign-storage`: Derive, merge, persist, and auto-prune `campaign-characters` snapshots from PC actors while keeping external/manual snapshots intact.
- `desktop-shell`: Label and search `Character-derived` snapshots in the Compendium Browser, support `"actions"` category preview/application, auto-reconcile on PC mutations, and mark derived rows auto-managed instead of manually removable.
- `p2p-lobby`: Trigger GM-authoritative reconciliation on remote PC mutations and replicate derived upserts/orphan deletions to all connected peers and `Welcome` snapshots without exposing monster/NPC data.

## Impact

- `crates/atelier-core/src/compendium.rs` — `CHARACTER_DERIVED_PACK_ID`, `is_character_derived_snapshot`, `derive_campaign_compendium_snapshots`, and `"actions"` support in `is_entry_applicable_to_character` / `apply_entry_to_sheet`.
- `crates/atelier-core/src/campaign.rs` — `CampaignStore::reconcile_character_compendium_snapshots` and unit tests.
- `crates/atelier-net/src/session.rs` — Integration test confirming derived snapshot replication and GM monster/NPC exclusion.
- `crates/atelier-app/src/main.rs` — `AtelierApp::sync_character_compendium_snapshots` wired to open and GM actor mutation paths, `Character-derived` UI badge/label/search, `"actions"` display label, and headless UI tests.
