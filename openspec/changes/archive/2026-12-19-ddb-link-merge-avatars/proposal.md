# Proposal

## Why

Every D&D Beyond import currently creates a brand-new `LocalCharacter` with no persistent link back to D&D Beyond. Whenever a player updates or levels up a character on D&D Beyond, they must re-import from scratch and lose local hit points, death saves, currency, custom actions/items, and campaign links. Short share links, exported PDF links, a browser JSON export helper, and automatic character portraits are also missing.

## What Changes

- Add optional persistent `DndBeyondSource` metadata (`character_id`, `campaign_id`, `avatar_url`, `last_synced_at`, `sync_outbound`, `sync_inbound`) and content-addressed `portrait_asset_hash` (stored under `<vault_dir>/portraits/`) to `LocalCharacter` in `atelier-core`.
- Extend `normalize_dndbeyond_target` to accept `ddb.ac/characters/<id>` (and `www.ddb.ac`) and `sheet-pdfs/..._<id>.pdf` URLs, and add a `dndbeyond_v5_json_url` helper with a one-click **Open JSON in Browser** button in the import/update modal.
- Stabilize D&D Beyond imported action, feature, spell, and custom-action IDs using D&D Beyond entity IDs (with unambiguous name fallback for pre-existing imports) and add `merge_dndbeyond_update` returning a structured `DndBeyondUpdateDiff` preview.
- Add an **Update from D&D Beyond** flow in the Local Character Vault editor (supporting public URL fetch or local `.json` upload) that refreshes D&D Beyond-sourced sheet data while preserving local play state (clamped HP, temp HP, death saves, clamped hit dice, exhaustion, conditions, inspiration, currency, custom non-DDB actions/items, and local notes) and existing campaign links.
- Add bounded, allowlisted off-UI-thread avatar downloading (`atelier-net` paired with `prepare_token_image` in `atelier-core`), vault portrait preview, and automatic portrait attachment when a GM spawns a token for a linked vault character.
- **Out of scope**: Authenticated sign-in (`wry`/`keyring`), spell slots and rests (`dnd5e` pack updates in Phase 2), outbound/inbound live sync (Phases 3–5), campaign SQLite schema changes, and remote-player-to-GM avatar P2P uploads.

## Capabilities

### New Capabilities
*(None)*

### Modified Capabilities
- `dndbeyond-importer`: Extend URL normalization (`ddb.ac`, `sheet-pdfs`), add non-fatal allowlisted portrait downloading, and add `merge_dndbeyond_update` with diff preview and stable limited-use ID matching.
- `offline-character-vault`: Persist optional `DndBeyondSource` and local `portrait_asset_hash` on `LocalCharacter`, handle `duplicate` and `copy_to_profile` rules cleanly, and attach stored portraits to GM-spawned linked tokens.

## Impact

- `crates/atelier-core`: `src/character_vault.rs`, `src/importers/dndbeyond.rs`.
- `crates/atelier-net`: `src/dndbeyond.rs`.
- `crates/atelier-app`: `src/main.rs`.
- Zero new external crates (`Cargo.toml` unchanged), zero auth required, zero SQLite schema bump, and zero P2P protocol changes.
