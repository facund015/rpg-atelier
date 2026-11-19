# Tasks: Pathfinder System Pack (`v0-2-system-pack-pathfinder`)

- [x] 1.1 Sync `main` and create branch `feat/v0-2-system-pack-pathfinder` with OpenSpec change artifacts
- [x] 2.1 Add `degree_step=N` and `nat_shift` directives and four-tier degree evaluation/formatting to `crates/atelier-core/src/dice.rs`
- [x] 2.2 Add unit tests in `dice.rs` for threshold boundaries, natural 20/1 tier shifts, and log parsing flags
- [x] 3.1 Author `crates/atelier-core/src/packs/pathfinder.json` and `crates/atelier-core/src/packs/pathfinder.rhai`
- [x] 3.2 Register `PATHFINDER_SYSTEM_ID` in `crates/atelier-core/src/system_pack.rs` and add unit tests for proficiencies, MAP, degrees, variants, conditions, and GM DCs
- [x] 4.1 Add SQLite storage round-trip verification for `"pathfinder"` in `crates/atelier-core/src/campaign.rs`
- [x] 4.2 Add headless GUI test `pathfinder_campaign_presets_gm_dc_and_four_degree_checks` in `crates/atelier-app/src/main.rs`
- [x] 5.1 Update `vault/00-Home.md` and `vault/10-Decisions/DEC-008 System Pack Depth and Rollout.md`
- [x] 5.2 Run `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, `npx --offline @fission-ai/openspec validate --strict --all`, and IP hygiene scan
