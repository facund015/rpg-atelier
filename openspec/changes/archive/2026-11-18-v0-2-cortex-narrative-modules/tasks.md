# Tasks

## 1. Dice Pool Threshold Exclusions (`atelier-core`)

- [x] 1.1 Extend `PoolDirectives`, `RollOutcome`, `parse_pool_expression`, `roll_dice_term`, `apply_pool_directives`, and `RollOutcome::summary()` in `crates/atelier-core/src/dice.rs` to support `exclude_max=V` with validation (`V > 0`), all-excluded failure reporting, and `Excluded(<=V): N` output; add deterministic unit tests in `dice::tests`.

## 2. Declarative Setup Presets & Contest Source Tracking (`atelier-core`)

- [x] 2.1 Add `PackSetupPreset` and `PackSetupSpec::presets` in `crates/atelier-core/src/system_pack.rs` and `source_actor_id: Option<i64>` (`#[serde(default)]`) on `OppositionChallenge` in `crates/atelier-core/src/campaign.rs`.

## 3. Expand Built-In Cortex Pack Modules (`atelier-core`)

- [x] 3.1 Update `crates/atelier-core/src/packs/cortex.json` with `keep1`, `opp_stress_die`, `exclude_twos`, `heroic6` attributes, conditional `value_set` (`classic6` and `heroic6` with statements, inline `question` choice, and `value_steps_summary`), `stress_six_corrupted` (six tracks `d6–d12` + `trauma_corrupted` toggle), `gm_bank_challenges` (separate `gm_opposition` and `gm_challenge_pool` sections), `goals`, `relationship_assets`, `catalyst_die`, `sfx_catalog`, and `setup.presets` (`standard`, `values_stress_challenges`).
- [x] 3.2 Update `crates/atelier-core/src/packs/cortex.rhai` within `max_expr_depths(32, 16)` to evaluate questioned values (`3x` die + tag), zero-PP corruption toggles, `opp_stress_die`, `exclude_max=2`, specialty >1 `-1 PP`, `value_steps_summary`, `catalyst_status`, `keep1`, `roll_challenge_pool`, and updated `roll_growth_pool` (`>= 2` dice, `;exclude=1`, optional `;target=N`).
- [x] 3.3 Update and add tests in `crates/atelier-core/src/system_pack.rs` and `crates/atelier-core/src/campaign.rs` verifying setup presets, narrative module evaluations, and SQLite v5 persistence of the expanded schema.

## 4. P2P Contest Protocol & Privacy Routing (`atelier-net`)

- [x] 4.1 Extend `ClientRequest::RollActorCheck` and `NetEvent::RemoteRollActorCheck` with `push_as_contest` and `contest_target_actor_id` in `crates/atelier-net/src/{protocol.rs,session.rs}`, update existing fixtures, and verify ownership/privacy enforcement.

## 5. Desktop UI Presets & Contest Escalation (`atelier-app`)

- [x] 5.1 Render one-click `Presets` buttons in `render_pack_setup_ui`, wrap roll-mode toggles (`horizontal_wrapped`), hide self-pushed Contests in `visible_challenges_for_actor`, add `Push roll as Contest` + target controls in the `Characters` drawer, and implement privacy-safe Contest enqueueing/escalation in `trigger_actor_check` and `NetEvent::RemoteRollActorCheck` with headless UI/protocol tests.

## 6. Verification & Hygiene

- [x] 6.1 Run `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, `npx --offline @fission-ai/openspec validate --strict --all`, and an IP hygiene scan confirming zero violations.
