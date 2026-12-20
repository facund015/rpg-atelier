# Design

## Context

See `proposal.md` for motivation and `DEC-013` / `DEC-014` for the approved zero-auth baseline and opt-in authenticated roadmap. Phase 1 builds strictly on existing crates and modules with no account sign-in required:
- `crates/atelier-core/src/character_vault.rs` (`LocalCharacter`, `CharacterVaultStore`)
- `crates/atelier-core/src/importers/dndbeyond.rs` (`normalize_dndbeyond_target`, `parse_dndbeyond_json`, `set_imported_character_edition`)
- `crates/atelier-core/src/assets.rs` (`prepare_token_image`)
- `crates/atelier-net/src/dndbeyond.rs` (`fetch_public_dndbeyond_character`, `spawn_public_dndbeyond_fetch`)
- `crates/atelier-app/src/main.rs` (`open_dndbeyond_import_modal`, `spawn_actor_token`, `open_folder_in_file_manager`)

## Goals / Non-Goals

**Goals:**
- Persist D&D Beyond character source metadata and content-addressed portraits across vault reloads without breaking existing `character_vault.json` files.
- Support non-destructive in-place updates from D&D Beyond (public URL or local `.json`) with a clear diff preview and stable ID matching.
- Fetch and normalize portraits safely off the UI thread and attach them automatically to GM-spawned linked tokens.

**Non-Goals:**
- No `Cargo.toml` dependency additions, no authenticated D&D Beyond sign-in, no spell slot/rest pack changes (Phase 2), no campaign SQLite schema bump, and no P2P protocol changes.

## Decisions

1. **Backward-compatible vault metadata and out-of-line portrait files**:
   - Add `DndBeyondSource` (`character_id: u64`, `campaign_id: Option<u64>`, `avatar_url: Option<String>`, `last_synced_at: Option<u64>`, `sync_outbound: bool`, `sync_inbound: bool`) and `portrait_asset_hash: Option<String>` to `LocalCharacter` using `#[serde(default, skip_serializing_if = "Option::is_none")]`.
   - Store normalized portrait bytes under `<vault_dir>/portraits/<blake3_hash>` via `CharacterVaultStore::{portraits_dir, store_portrait, load_portrait}` rather than base64-inlining inside `character_vault.json`.
   - `duplicate` clears `dndbeyond_source` (forking a local copy) and retains `portrait_asset_hash`. `copy_to_profile` keeps `dndbeyond_source` identifiers/URL/timestamp while resetting `sync_outbound = false` and `sync_inbound = false`.
   - Alternative rejected: storing image bytes inside `character_vault.json` (bloats JSON reads/writes on every sheet save).

2. **Extended URL normalization and browser JSON export helper**:
   - Accept `ddb.ac/characters/<id>` and `www.ddb.ac/characters/<id>`.
   - Accept `dndbeyond.com/sheet-pdfs/..._<id>.pdf` and `www.dndbeyond.com/sheet-pdfs/..._<id>.pdf` (case-insensitive `.pdf` suffix, extracting ASCII digits after the final `_`).
   - Add `dndbeyond_v5_json_url(character_id: u64) -> String` returning `https://character-service.dndbeyond.com/character/v5/character/{id}?includeCustomItems=true`, reused by both normalization and the UI's **Open JSON in Browser** button (`open` / `explorer` / `xdg-open`, mirroring `open_folder_in_file_manager`, validating the exact canonical URL prefix before launching).

3. **Stable DDB IDs and `merge_dndbeyond_update` partition**:
   - Upgrade generated IDs to use DDB entity IDs where present (with collision deduplication and index fallback only when DDB omits an ID): `ddb_act_{bucket}_{id}_{entity_type_id}`, `ddb_custom_{id}`, `ddb_spell_{id}`, `ddb_clsfeat_{def_id}`, `ddb_trait_{def_id}`, `ddb_feat_{def_id}`.
   - Match existing `SheetAction` entries during merge first by exact `id`, then by unambiguous `(category, normalized_name)` fallback for pre-Phase-1 legacy index IDs.
   - **Refreshed from incoming payload**: ability scores, classes/level, `max_hp`, `hit_dice_max`, `hit_die_size`, `ac`/`shield_*`, `speed`, `init_misc_bonus`, saves/skills/expertise, lineage/background/alignment/masteries, defenses, `spellcasting_ability`/`spell_misc_bonus`, and `ddb_*` entries in `sheet_attacks`, `sheet_spells`, `sheet_features`, and `sheet_inventory` (retaining matched `uses_remaining` clamped to `0..=new_uses_max`).
   - **Preserved from local character**: `id`, `profile_id`, `links`, `compendium_snapshots`, `created_at`, user's chosen `edition` (converting incoming via `set_imported_character_edition` if needed), `hp` clamped to `0..=new_max_hp`, `temp_hp`, `death_save_successes`, `death_save_failures`, `hit_dice_remaining` clamped to `0..=new_hit_dice_max`, `exhaustion`, `surprised`, `concentrating`, `inspiration`/`heroic_inspiration`, `currency`, non-`ddb_` custom actions/items (such as `custom:*`), non-empty local `feats_notes`/`general_feats`, unknown custom keys, and `sync_outbound`/`sync_inbound` flags.
   - Return a structured `DndBeyondUpdateDiff` (level, max HP, AC, speed, ability deltas, added/removed/updated DDB actions/spells/features/items, preserved custom entry counts, avatar change flag) for preview before committing.

4. **Strict allowlisted async avatar fetching**:
   - Validate HTTPS URLs (no userinfo, no custom ports) against `ALLOWED_DNDBEYOND_AVATAR_HOSTS`: `dndbeyond.com`, `www.dndbeyond.com`, `media.dndbeyond.com`, `media-waterdeep.cursecdn.com`.
   - Disable automatic redirects and manually follow at most 2 redirects, re-validating every hop against the same allowlist.
   - Enforce a 5 MiB body limit and 10 s timeout, run off the UI thread with generation-guarded cancellation (`DndBeyondAvatarFetchTask`), normalize bytes through `prepare_token_image`, and treat all failures as non-fatal warnings.

5. **GM token auto-portrait**:
   - In `spawn_actor_token`, when an actor links to a local vault character carrying `portrait_asset_hash` and the portrait file exists in `<vault_dir>/portraits/`, store the asset in campaign SQLite via `store.store_asset`, set `token.image_asset_hash`, and publish via `HostCommand::PublishAsset` when hosting.
   - When an in-place D&D Beyond update replaces a character's portrait hash, update linked tokens on an open GM campaign only if their `image_asset_hash` is `None` or matches the previous portrait hash (never overwrite a user-chosen custom token image).

## Risks / Trade-offs

- [Legacy Phase 0/v0.4 imports use index-based `ddb_act_*` IDs] -> Unambiguous `(category, normalized_name)` fallback preserves remaining limited uses on the first update and migrates entries to stable IDs.
- [D&D Beyond CDN hosts could change] -> Centralize allowed hosts in one constant slice so updates are single-line changes while SSRF protection stays strict; failures stay non-fatal.
- [Remote players cannot push vault portraits into GM campaign SQLite without a protocol change] -> Deferred until a later phase; GM-hosted tokens and local vault previews display portraits immediately.
