# Tasks

## 1. Core Derivation & Reconciliation (`atelier-core`)

- [x] 1.1 Add `CHARACTER_DERIVED_PACK_ID`, `is_character_derived_snapshot`, and `"actions"` support in `is_entry_applicable_to_character` and `apply_entry_to_sheet` in `crates/atelier-core/src/compendium.rs`, verified with `cargo check -p atelier-core`.
- [x] 1.2 Implement `derive_campaign_compendium_snapshots` in `crates/atelier-core/src/compendium.rs` extracting structured `spells`, `items`, `feats`, and `actions` from `actor_kind == "pc"` actors only (omitting ephemeral play state, bare identity labels, monsters, and NPCs), with deterministic `campaign-characters:<category>:<slug>` IDs (`blake3` tie-breaker on empty/colliding ASCII slugs) and cross-PC richness merging.
- [x] 1.3 Implement transactional `CampaignStore::reconcile_character_compendium_snapshots` (`ReconciledSnapshots { upserted, deleted_ids }`) in `crates/atelier-core/src/campaign.rs` performing semantic diffs against existing `campaign-characters` rows only, leaving external/manual snapshots untouched, and add unit tests covering D&D Beyond + custom PCs, monster/NPC exclusion, external collision coexistence, richness merge, non-ASCII slug stability, no-op diff on ephemeral ticks, and orphan pruning; verify `cargo test -p atelier-core`.

## 2. P2P Replication Verification (`atelier-net`)

- [x] 2.1 Add an integration test in `crates/atelier-net/src/session.rs` confirming GM host reconciliation broadcasts `CompendiumSnapshotUpserted` / `CompendiumSnapshotDeleted` for derived PC entries to connected peers and `Welcome` snapshots while never replicating monster/NPC entries; verify `cargo test -p atelier-net -- --test-threads=1`.

## 3. Desktop Sync Hooks & Compendium Browser UI (`atelier-app`)

- [x] 3.1 Add `AtelierApp::sync_character_compendium_snapshots` in `crates/atelier-app/src/main.rs` (reconciling via `CampaignStore`, updating `snap.compendium_snapshots`, invalidating preview cache, and broadcasting diffs when hosting) and wire it into campaign open/create/load, local actor create/update/delete, vault import to campaign, D&D Beyond sync/merge, remote actor create/update/draft fast-forward, and GM conflict accept/merge paths.
- [x] 3.2 Update the Compendium Browser in `crates/atelier-app/src/main.rs` to add `"actions" => "Actions"` in `compendium_category_display_label`, label derived entries as `Character-derived` in both list rows and preview metadata, match `"character-derived"` in search, and replace manual `Remove` on derived rows with `"Auto-synced from campaign PCs"`.
- [x] 3.3 Add headless UI tests in `crates/atelier-app/src/main.rs` verifying `Character-derived` labeling/search, coexistence with an external snapshot of the same name, applying a derived `"actions"` entry to another PC, auto-sync/auto-prune on PC create/edit/delete, and hidden manual `Remove` button on derived snapshots; verify `cargo test -p atelier-app`.

## 4. Full Verification

- [x] 4.1 Run `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, `cargo build --workspace`, and `openspec validate "character-compendium-snapshots" --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Sync delta specs into main specs, archive the change with `openspec-archive-change`, and update `vault/30-Open-Questions/OPEN-008 Character-Derived Compendium Snapshot Lifecycle.md` (`resolved` -> `DEC-016`), `vault/30-Open-Questions/_Open-Questions-MOC.md`, and `vault/00-Home.md`.
- Commit, push, and open a PR onto `main` closing GitHub issue #95.
