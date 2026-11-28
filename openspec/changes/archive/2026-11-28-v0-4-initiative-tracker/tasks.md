## Tasks
- [x] 1. Sync `main`, create branch `feat/initiative-tracker`, and scaffold OpenSpec change `v0-4-initiative-tracker`
- [x] 2. Implement `InitiativeEntry`, `InitiativeState`, SQLite v12 -> v13 migration, `save_initiative`, delete cleanup, and migration test in `crates/atelier-core/src/campaign.rs`
- [x] 3. Add `ClientRequest::RollActorInitiative`, `ServerBroadcast::InitiativeUpdated`, player sanitization in `snapshot_for_peer` & `broadcast_server_message`, and P2P test in `crates/atelier-net`
- [x] 4. Add active-turn battlemap token halo and `"TURN"` badge in `crates/atelier-app/src/canvas.rs` with unit test
- [x] 5. Implement `DrawerTab::Initiative`, pinned active-turn banner, controller methods, P2P wiring, visibility/delete sync, and headless UI test in `crates/atelier-app/src/main.rs`
- [x] 6. Verify `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `git diff --check`
