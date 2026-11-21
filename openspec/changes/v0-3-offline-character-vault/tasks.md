# Tasks

## 1. Profile-Scoped Offline Character Vault Store

- [ ] 1.1 Implement `crates/atelier-core/src/character_vault.rs` persisting `LocalCharacter` records (profile-scoped ID, name, `system_id`, setup selection, edition, assembled `manifest_json`, `sheet_json`, attached compendium snapshots, local revision, and `CampaignActorLink` records) in `<data_dir>/character_vault.json`; verify create, edit, duplicate, delete, profile isolation, and link compatibility checks (`system_id` + `edition`) with `cargo test -p atelier-core character_vault`.
- [ ] 1.2 Implement sync-status derivation (`Synced`, `Local Ahead`, `Campaign Ahead`, `Diverged`) and dirty-state tracking relative to `last_synced_rev` and `last_synced_sheet_json` in `character_vault.rs`; verify all four sync states and unlink behavior via unit tests.

## 2. Persistent Campaign Linking over P2P Lobby & Local GM Campaigns

- [ ] 2.1 Extend `crates/atelier-net` client/host session handling to bind a local vault character to an owned campaign actor (or create an owned actor from vault data) and route subsequent `Push` updates through `SubmitActorDraft` with `base_rev = last_synced_rev`, `gm_only` sanitization, fast-forward on match, and GM three-way conflict queuing on divergence; verify with `cargo test -p atelier-net`.
- [ ] 2.2 Support direct local GM import/linking from the Offline Character Vault into an open local SQLite campaign in `crates/atelier-app/src/main.rs`; verify imported actor fields and link persistence across reopen.

## 3. Player Launcher Local Characters Workspace & Sync UI

- [ ] 3.1 Add the `Local Characters` roster and offline Character Builder workspace (reusing the pack sheet renderer, live Rhai derived evaluation, and optional mounted Compendium Browser insertion) inside the `Player / Co-GM` Launcher in `crates/atelier-app/src/main.rs`; verify create/edit/delete and offline derived stat updates with `cargo test -p atelier-app`.
- [ ] 3.2 Add link/unlink, sync status badges, `Push to Campaign`, and `Pull to Vault` controls inside the live session `Characters` drawer, unifying linked vault characters with existing offline draft indicators; verify push, pull, and diverged-conflict flows with `cargo test -p atelier-app`.

## 4. Workspace Verification

- [ ] 4.1 Run `cargo clippy --workspace --all-targets -- -D warnings` and workspace tests across `atelier-core`, `atelier-net`, and `atelier-app`.
