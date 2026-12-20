# Tasks

## 1. Vault Metadata and Portrait Storage (`atelier-core`)

- [x] 1.1 Add `DndBeyondSource`, optional `LocalCharacter::{dndbeyond_source, portrait_asset_hash}`, `CharacterVaultStore::{find_by_dndbeyond_id, apply_dndbeyond_update, portraits_dir, store_portrait, load_portrait}`, and `duplicate`/`copy_to_profile` rules in `crates/atelier-core/src/character_vault.rs`; verify with unit tests covering backward-compatible legacy JSON load, persistence, `duplicate`, `copy_to_profile`, and portrait store/load.

## 2. URL Normalization, Stable DDB IDs, and Re-Import Merge (`atelier-core`)

- [x] 2.1 Extend `normalize_dndbeyond_target` for `ddb.ac/characters/<id>` (and `www.ddb.ac`) and `sheet-pdfs/..._<id>.pdf`, add `dndbeyond_v5_json_url` and `validate_dndbeyond_avatar_url`, and populate `dndbeyond_source` (`character_id`, `campaign.id`, `decorations.avatarUrl` falling back to `avatarUrl`) in `parse_dndbeyond_json`; verify with unit tests covering valid/invalid targets, avatar URL allowlist, and `set_imported_character_edition` preservation.
- [x] 2.2 Upgrade DDB action/feature/spell/custom-action IDs to use stable DDB entity IDs (with collision deduplication and index fallback) and implement `merge_dndbeyond_update` plus `DndBeyondUpdateDiff` in `crates/atelier-core/src/importers/dndbeyond.rs`; verify with unit tests covering HP clamping, temp HP, death saves, currency, custom non-DDB actions/items/notes, edition preservation, and reordered limited-use matching (including legacy `ddb_act_*` fallback).

## 3. Async Allowlisted Avatar Fetcher (`atelier-net`)

- [x] 3.1 Add `fetch_dndbeyond_avatar_from_url`, `fetch_dndbeyond_avatar`, and `spawn_dndbeyond_avatar_fetch` (5 MiB limit, 10 s timeout, max 2 allowlisted HTTPS redirects, cancellation, `prepare_token_image` normalization) in `crates/atelier-net/src/dndbeyond.rs`, and backfill `dndbeyond_source.character_id` from normalized URL targets when absent in JSON; verify with mock HTTP server unit tests covering valid PNG fetch, oversized rejection, disallowed redirect rejection, and cancellation.

## 4. Update Modal, Diff Preview, Browser JSON Helper, and Portrait Wiring (`atelier-app`)

- [x] 4.1 Add **Update from D&D Beyond** action on DDB-linked vault characters, update-mode review with `DndBeyondUpdateDiff` preview, **Open JSON in Browser** helper button, and async background avatar fetch plus portrait thumbnail preview in `crates/atelier-app/src/main.rs`; verify with headless UI/app tests covering update-from-JSON merge, diff display, link preservation, and cancellation.
- [x] 4.2 Wire stored vault portraits into `spawn_actor_token` (and linked-token portrait refresh when `image_asset_hash` is `None` or matches the previous portrait hash) in `crates/atelier-app/src/main.rs`; verify with unit tests confirming GM token spawn attaches the vault portrait hash without overwriting user-customized token images.

## 5. Workspace Verification

- [x] 5.1 Run `cargo test --workspace` and confirm all unit and UI tests pass with zero warnings or errors.

## Workflow follow-up

- Sync delta specs to `openspec/specs/` and archive `ddb-link-merge-avatars` after implementation and review pass (`openspec-archive-change`).
- Commit, push `feat/ddb-phase1-link-merge-avatars`, and open a pull request onto `main`.
