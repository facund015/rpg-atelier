# Proposal

## Why

The initial modular `"cortex"` pack provides trait sets, standard values, 3/5-track stress, and separate GM Bank or Crisis Pool modes, but narrative-heavy Cortex Prime configurations require additional building blocks: 6-attribute heroic spreads, 6 values with statements, inline questioning, and a 15-step check, 6 stress/trauma tracks (with zero-cost self-inclusion for the sixth dark/corruption track and no `d4` stress or complications), simultaneous GM Bank + single-die Challenge Pools, Goals, Relationship Assets, Catalyst dice with value-cap validation, SFX catalogs, `keep1`, opponent stress dice, specialty PP tracking, `exclude_max=2` (`1s & 2s`) threshold exclusions, one-click Launcher setup presets, and player-initiated or GM-initiated Contest escalation through the Opposition Queue.

## What Changes

- **System-agnostic face-threshold pool exclusions (`dice.rs`)**: Extend `pool(...)` syntax with `exclude_max=V` alongside `exclude=V` so rolls at or below `V` are excluded from totals/effect dice and trigger `all_excluded` when every main die is excluded, logged as `Excluded(<=V): N`.
- **Declarative setup presets (`system_pack.rs`, `main.rs`)**: Add `PackSetupPreset` definitions (`presets`) on `PackSetupSpec` and render one-click preset buttons in the GM Launcher `System Modules` card.
- **Expanded `"cortex"` modules (`cortex.json`, `cortex.rhai`)**:
  - Add `heroic6` Attributes and `heroic6` Values (six values with statements, inline `Off / Use / Question (3x)` selector, `0` shut-down state, and a `N/15 steps` derived summary).
  - Add `stress_six_corrupted` (six stress + six trauma tracks `[0, 6, 8, 10, 12]`, zero PP cost for toggling the sixth stress/trauma track).
  - Add `gm_bank_challenges` combining GM Bank PP and opposition extra dice (in `gm_opposition`) with single-die Challenge Pool rows (in a separate `gm_challenge_pool` `gm_only` section) and `roll_challenge_pool`.
  - Add `goals`, `relationship_assets`, `catalyst_die` (with max-Value cap validation and Twist status), and `sfx_catalog` options under `character_extras`.
  - Add `keep1` roll mode, `opp_stress_die`, `exclude_twos` (`exclude_max=2`), specialty >1 `-1 PP` counting, growth pool minimum-2-die + `exclude=1` + target support, and two setup presets (`standard` and `values_stress_challenges`).
- **Contest pushing via the Opposition Queue (`campaign.rs`, `protocol.rs`, `session.rs`, `main.rs`)**: Add `source_actor_id` on `OppositionChallenge`, `push_as_contest` and `contest_target_actor_id` on `ClientRequest::RollActorCheck` / `NetEvent::RemoteRollActorCheck`, `Push roll as Contest` UI controls with wrapped roll-mode toggles, self-pushed challenge hiding, and privacy-safe authoritative reply routing back to the challenger when beating a queued Contest.

### Non-Goals / Out of Scope
- Automatically mutating character stress, stepping down questioned values, or rebalancing 15-step budgets after rolls.
- Interactive post-roll die picking dialogs or guided character creation wizards.
- SQLite schema migration beyond v5 (`opposition_queue` remains session runtime state and `system_config` already stores assembled pack manifests).

## Capabilities

### Modified Capabilities
- `dice-roller`: Support `exclude_max=V` face-threshold filtering and `Excluded(<=V)` reporting in pool expressions.
- `system-packs`: Support declarative `setup.presets` and expand `"cortex"` with narrative heroic/stress/challenge/catalyst/goal modules and presets.
- `p2p-lobby`: Transmit `push_as_contest` and optional `contest_target_actor_id` on `RollActorCheck` while enforcing actor ownership and privacy-safe Contest target resolution on the host.
- `desktop-shell`: Render one-click `Presets` in `System Modules`, wrap roll-mode toggles cleanly, and provide `Push roll as Contest` UI and bi-directional Contest escalation via the Opposition Queue.

## Impact
- `crates/atelier-core/src/{dice.rs,system_pack.rs,campaign.rs}` and `crates/atelier-core/src/packs/{cortex.json,cortex.rhai}`
- `crates/atelier-net/src/{protocol.rs,session.rs}`
- `crates/atelier-app/src/main.rs`
