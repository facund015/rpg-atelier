# Proposal

## Why

On `"dnd5e"` sheets, attack/save damage, spell slot spends, and limited-use decrements already update state automatically, but several built-in `"dnd5e"` rolls still only log text without updating character or encounter state: `death_save` (Issue #132), `hit_die_recovery`, concentration saves after damage, remote player `initiative` checks, and standalone Vault/Offline Sheet self-healing actions. Automating all `"dnd5e"` roll effects in one scoped change keeps sheet vitals, encounter turn order, and D&D Beyond outbound sync consistent while leaving `pathfinder` and `cortex` automations for separate per-system proposals.

## What Changes

- **Death Saving Throws & Zero-HP Transitions (Issue #132)**:
  - Rolling `death_save` on `"dnd5e"` sheets automatically updates `death_save_successes`, `death_save_failures` (clamped `0..=3`), and `hp`: natural `20` sets `hp = 1` and clears both counters; natural `1` adds `+2` failures; total `>= 10` adds `+1` success; total `< 10` adds `+1` failure.
  - Healing from `0 HP` to `> 0 HP` resets both counters to `0` on sheets tracking those fields.
  - Taking effective HP damage past `temp_hp` while already at `0 HP` adds `+1` failure (`+2` on a critical hit) on tracked `"dnd5e"` sheets.
  - Applies across Host live play, Remote Player live play, Character Vault, and Offline Sheet views, propagating changes to D&D Beyond outbound sync when linked.
- **Hit Die Recovery (`hit_die_recovery`)**:
  - Rolling `hit_die_recovery` on `"dnd5e"` sheets verifies `hit_dice_remaining > 0` (rejecting cleanly when empty), decrements `hit_dice_remaining` by `1`, heals `hp` by `max(0, total)` clamped to `max_hp`, and clears death save counters when healing from `0 HP`.
  - Applies across Host live play, Remote Player live play, Character Vault, and Offline Sheet views.
- **Concentration Tracking & Damage CON-Save Prompts**:
  - Executing a `"dnd5e"` action with `concentration: true` sets `concentration_spell` on the sheet (replacing any previously tracked spell), rendered as an interactive `Concentrating: <Spell> [×]` chip in the character header card and cleared on Long Rest or dropping to `0 HP`.
  - Taking effective HP damage while concentrating and remaining above `0 HP` in live play automatically queues a `CON` saving throw `OppositionChallenge` with `DC = max(10, floor(damage / 2))` and `PendingSaveEffect.concentration_check = true`. Succeeding logs `MAINTAINED` and keeps `concentration_spell`; failing logs `BROKEN` and clears `concentration_spell`.
- **Remote Player `initiative` Check Sync**:
  - Add optional `#[serde(default)] action_id: Option<String>` to `ClientRequest::RollActorCheck` and `NetEvent::RemoteRollActorCheck` so remote player `Checks & Rolls` rolls run the same authoritative post-roll hooks (`death_save`, `hit_die_recovery`, and syncing `initiative` into the Initiative Tracker when active or enrolled).
- **Standalone Vault & Offline Sheet Self-Healing**:
  - Executing a direct healing action (`healing_formula`, without attack or save) inside `execute_standalone_sheet_action` updates `hp` via `resolve_healing_against_sheet`, persists the mutation, and triggers D&D Beyond outbound sync for linked Vault characters.

### Out of Scope

- `pathfinder` (`recovery_check`, `initiative_stealth`) and `cortex` automated roll effects (tracked in separate per-system proposals).
- Automated condition badges or markers on map tokens (Issue #128).
- Dedicated rest-menu hit-die spending UI or automated exhaustion effects.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `actions-and-combat-math`: Add automated `"dnd5e"` death saving throw and zero-HP state transitions, `hit_die_recovery` and standalone self-healing HP updates, and concentration tracking with automatic damage saving-throw queuing.
- `initiative-tracker`: Extend P2P encounter sync so remote player `RollActorCheck` requests carrying `action_id: "initiative"` sync into active or enrolled encounters identically to host rolls.

## Impact

- `crates/atelier-core`: New pure helpers in `combat.rs` and zero-HP heal reset in `campaign.rs` (`apply_hp_delta`), plus optional `concentration_check: bool` on `PendingSaveEffect`.
- `crates/atelier-net`: Backward-compatible optional `action_id: Option<String>` field on `ClientRequest::RollActorCheck` and `NetEvent::RemoteRollActorCheck`.
- `crates/atelier-app`: Shared post-roll and post-damage orchestration helpers, `Concentrating: <Spell> [×]` chip in `render_character_header_card`, standalone self-healing persistence in `execute_standalone_sheet_action`, and unit/UI integration tests.
- Zero new crate dependencies; existing `--no-default-features` builds remain warning-free.
