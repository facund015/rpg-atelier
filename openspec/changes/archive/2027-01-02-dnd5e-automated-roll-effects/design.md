# Design

## Context

See `proposal.md` for motivation and scope. On `"dnd5e"` sheets today, attack/save damage uses `resolve_damage_against_sheet`, healing uses `resolve_healing_against_sheet`, and rests use `apply_dnd5e_rest`, while `Checks & Rolls` (`death_save`, `hit_die_recovery`, remote `initiative`) and `execute_standalone_sheet_action` healing only update log/status text. `ClientRequest::RollActorCheck` also omits `action_id`, so remote check rolls cannot run action-specific post-roll hooks on the host.

## Goals / Non-Goals

**Goals:**
- Keep all `"dnd5e"` roll-state transitions in pure, unit-tested `atelier-core` functions reused across Host, Remote Player, Character Vault, and Offline Sheet flows.
- Preserve wire compatibility with existing `v0.3.0` peers via `#[serde(default)]` fields.
- Keep `"pathfinder"` and `"cortex"` behavior completely untouched.

**Non-Goals:**
- Modifying `pathfinder` or `cortex` scripts or roll handlers.
- Adding token condition badges (Issue #128) or rest-menu hit-die spending dialogs.

## Decisions

### 1. Pure `"dnd5e"` State Helpers in `atelier-core`
- **`crates/atelier-core/src/combat.rs`**:
  - `DeathSaveResult` + `apply_dnd5e_death_save_roll(sheet_json: &str, outcome: &dice::RollOutcome) -> Option<(String, DeathSaveResult)>`:
    - Inspects the kept `d20` roll (`rolls.iter().find(|r| r.kept && r.sides == 20)`) for natural `20` and natural `1`.
    - Natural `20`: sets `hp = 1` (if `max_hp > 0`), resets `death_save_successes = 0` and `death_save_failures = 0`.
    - Natural `1`: adds `+2` to `death_save_failures` (clamped `0..=3`).
    - Total `>= 10`: adds `+1` to `death_save_successes` (clamped `0..=3`).
    - Total `< 10`: adds `+1` to `death_save_failures` (clamped `0..=3`).
  - `HitDieRecoveryResult` + `apply_dnd5e_hit_die_recovery(sheet_json: &str, rolled_total: i32) -> Result<(String, HitDieRecoveryResult), &'static str>`:
    - Rejects with an error when `hit_dice_remaining <= 0`.
    - Decrements `hit_dice_remaining` by `1` and applies `max(0, rolled_total)` via `apply_hp_delta` (so healing from `0 HP` also clears death save counters).
  - `apply_dnd5e_zero_hp_damage_failure(sheet_json: &str, old_hp: i64, damage_past_temp: i64, is_crit: bool) -> Option<(String, i64)>`:
    - Returns `Some` only when `old_hp == 0 && damage_past_temp > 0` and the sheet either explicitly tracks `death_save_failures` or has `actor_kind != "monster"` alongside `"dnd5e"` vital keys (`death_save_successes` / `hit_dice_max` / `hp`).
    - Adds `+2` on `is_crit`, else `+1`, clamped to `3`.
  - `extract_concentration_spell(sheet_json: &str) -> Option<String>`, `set_concentration_spell(sheet_json: &str, spell: Option<&str>) -> Option<String>`, and `concentration_save_dc(damage: i64) -> i32` (`10.max((damage / 2) as i32)`).
  - In `apply_dnd5e_rest`, clear `concentration_spell` on `RestKind::Long`.
  - Add `#[serde(default)] pub concentration_check: bool` to `PendingSaveEffect` (backward-compatible).
- **`crates/atelier-core/src/campaign.rs`**:
  - In `apply_hp_delta`: when `delta > 0 && old_hp == 0 && hp > 0`, reset `death_save_successes` and `death_save_failures` to `0` **only if those keys already exist** in the sheet object. This avoids injecting `"dnd5e"` fields into `"pathfinder"` or `"cortex"` sheets.

### 2. Backward-Compatible `action_id` on `RollActorCheck`
- Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub action_id: Option<String>` to `ClientRequest::RollActorCheck` in `crates/atelier-net/src/protocol.rs` and `pub action_id: Option<String>` to `NetEvent::RemoteRollActorCheck` in `crates/atelier-net/src/session.rs`.
- Older messages lacking `action_id` deserialize as `None` without error.

### 3. Unified App Orchestration (`crates/atelier-app/src/main.rs`)
- **Post-roll check helper**: `apply_dnd5e_check_roll_effect_on_sheet(sheet_json, action_id, outcome)` called from Host `trigger_actor_check`, Host `NetEvent::RemoteRollActorCheck`, Offline Sheet `ops.trigger_check`, and Character Vault `ops.trigger_check`, strictly gated on `system_id == DEFAULT_SYSTEM_ID`.
- **Pre-roll `hit_die_recovery` guard**: verify `hit_dice_remaining > 0` before sending P2P requests or evaluating dice, and enforce authoritatively on the Host as well.
- **Post-damage helper**: `handle_dnd5e_post_damage_effects(&mut self, actor_id, old_hp, new_hp, effective_total, temp_hp_absorbed, is_crit)` called from all live damage paths:
  - `execute_actor_action_authoritative` (attack hit and direct damage)
  - `resolve_pending_save_for_actor` (non-concentration save damage)
  - GM/token HP adjustment (`delta < 0` in `apply_hp_delta` call site)
  When `old_hp == 0`, adds death-save failures (if tracked). When `concentration_spell` is set and `new_hp == 0`, clears `concentration_spell` immediately without queuing a save. When `concentration_spell` is set, `effective_total > 0`, and `new_hp > 0`, queues a `CON` saving throw `OppositionChallenge` with `concentration_check: true` and `DC = concentration_save_dc(effective_total)`.
- **`resolve_pending_save_for_actor`**: when `pending.concentration_check` is true, log `MAINTAINED` on `total >= DC` or `BROKEN` on failure (clearing `concentration_spell` and broadcasting the actor update).
- **Character Header Chip**: `render_character_header_card` renders `Concentrating: <Spell> [×]` on `"dnd5e"` sheets when `concentration_spell` is non-empty, working in live, Character Vault, and Offline Sheet views.
- **Remote `initiative` check sync**: inside `NetEvent::RemoteRollActorCheck`, when `action_id.as_deref() == Some("initiative")` and the encounter is active or the actor is already enrolled, call `sync_rolled_actor_initiative` with the rolled total and tiebreaker.
- **Standalone healing**: inside `execute_standalone_sheet_action`, when neither attack nor save is set and `healing_formula` is present, call `resolve_healing_against_sheet(&sheet_json, heal_amt)` to update `sheet_json` and set `mutated = true` (existing Vault/Offline callers persist and trigger D&D Beyond outbound sync for Vault).
- **D&D Beyond outbound sync**: check live-actor mutation save path (`save_and_broadcast_actor_update`) to confirm whether linked local Vault entries propagate `hp` and `death_save_*` outbound automatically; if not, keep existing outbound sync invocation pattern consistent with `execute_vault_action` and live sheet edits.

## Risks / Trade-offs

- **Risk: Monsters at 0 HP accumulating death save failures** → Mitigation: `apply_dnd5e_zero_hp_damage_failure` skips `actor_kind == "monster"` unless `death_save_failures` is explicitly present on the sheet.
- **Risk: Older peers omitting `action_id` on `RollActorCheck`** → Mitigation: `#[serde(default)]` deserializes missing `action_id` as `None`.
- **Risk: Duplicate concentration saves or zero-HP checks across damage paths** → Mitigation: Centralize all live post-damage checks inside `handle_dnd5e_post_damage_effects` and avoid recursing when `pending.concentration_check` resolves.
