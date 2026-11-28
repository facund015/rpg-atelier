## Tasks
- [x] 1. Sync `main` and create branch `feat/actions-targeting-and-combat-math` plus OpenSpec change `v0-4-actions-targeting-and-combat-math`
- [x] 2. Implement `crates/atelier-core/src/combat.rs` (actions, defenses, damage/healing math, critical formula doubling, use counters, and tests)
- [x] 3. Extend `crates/atelier-core/src/campaign.rs` (`PublicTarget`, `compute_public_targets`, `OppositionChallenge.target_is_gm` / `pending_save`) and `crates/atelier-core/src/compendium.rs` (`apply_entry_to_sheet` structured actions & defenses)
- [x] 4. Extend `crates/atelier-net` (`ExecuteActorAction`, `PublicTargetsUpdated`, `challenge_visible_to`, `snapshot_for_peer`, private/public sync tests)
- [x] 5. Implement `AtelierApp` action execution engine, save-contest auto-resolution, `Actions, Spells & Features` / `Defenses` / save prompt UI, and Issue #69 player Contest targeting + GM responder workflow in `crates/atelier-app/src/main.rs`
- [x] 6. Verify `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `git diff --check`
