# Tasks: Offline Character Drafts & Conflict Resolution (`v0-2-offline-character-drafts`)

- [x] 1.1 Sync `main` and create branch `feat/v0-2-offline-character-drafts` with OpenSpec change artifacts
- [x] 2.1 Add `ActorRecord.rev`, schema v6 migration, revision increment on `update_actor`, and unit test in `crates/atelier-core/src/campaign.rs`
- [x] 3.1 Extend `SavedLobby` with `CachedPlayerActor` draft storage/discard/sync API and tests in `crates/atelier-net/src/lobbies.rs`
- [x] 3.2 Add `ClientRequest::SubmitActorDraft` and `NetEvent::RemoteSubmitActorDraft` with strict ownership enforcement and tests in `crates/atelier-net/src/{protocol.rs,session.rs}`
- [x] 4.1 Wire offline sheet editor, reconnect draft submission, host fast-forward vs conflict queue, and GM resolution UI (`Accept`, `Merge`, `Reject`) in `crates/atelier-app/src/main.rs`
- [x] 4.2 Add headless integration test `offline_character_drafts_fast_forward_and_gm_conflict_resolution` in `crates/atelier-app/src/main.rs`
- [x] 5.1 Update `vault/00-Home.md` and verify `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `npx --offline @fission-ai/openspec validate --strict --all`
