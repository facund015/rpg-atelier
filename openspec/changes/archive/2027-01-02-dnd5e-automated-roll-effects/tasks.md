# Tasks

## 1. Core Combat & Campaign Helpers

- [x] 1.1 Add `DeathSaveResult`, `apply_dnd5e_death_save_roll`, `HitDieRecoveryResult`, `apply_dnd5e_hit_die_recovery`, `apply_dnd5e_zero_hp_damage_failure`, `extract_concentration_spell`, `set_concentration_spell`, `concentration_save_dc`, and `PendingSaveEffect.concentration_check` (`#[serde(default)]`) in `crates/atelier-core/src/combat.rs`; clear `concentration_spell` on `RestKind::Long` in `apply_dnd5e_rest`; update `apply_hp_delta` in `crates/atelier-core/src/campaign.rs` to reset existing `death_save_successes`/`death_save_failures` when healing from `0 HP` to `> 0 HP`; add unit tests and verify with `RUSTFLAGS="-D warnings" cargo test -p atelier-core`.

## 2. Protocol Compatibility

- [x] 2.1 Add optional `#[serde(default, skip_serializing_if = "Option::is_none")] pub action_id: Option<String>` to `ClientRequest::RollActorCheck` (`crates/atelier-net/src/protocol.rs`) and `pub action_id: Option<String>` to `NetEvent::RemoteRollActorCheck` (`crates/atelier-net/src/session.rs`), forwarding it cleanly and adding a backward-compatibility deserialization test; verify with `RUSTFLAGS="-D warnings" cargo test -p atelier-net --lib`.

## 3. Death Saves & Hit Die Recovery

- [x] 3.1 Wire `death_save` and `hit_die_recovery` post-roll automation (plus pre-roll `hit_dice_remaining > 0` check on client and host) through a shared `apply_dnd5e_check_roll_effect_on_sheet` helper across Host `trigger_actor_check`, Host `NetEvent::RemoteRollActorCheck`, Offline Sheet `ops.trigger_check`, and Character Vault `ops.trigger_check`, persisting updates and propagating D&D Beyond outbound sync when linked; verify with `cargo check -p atelier-app`.

## 4. Remote Initiative Check Sync

- [x] 4.1 Wire `action_id.as_deref() == Some("initiative")` inside `NetEvent::RemoteRollActorCheck` to call `sync_rolled_actor_initiative` when the encounter is active or the actor is already enrolled, matching host `trigger_actor_check` behavior; verify with `cargo check -p atelier-app`.

## 5. Concentration Tracking & Post-Damage Effects

- [x] 5.1 Record `concentration_spell` when executing a `"dnd5e"` action with `concentration: true` across live play, Vault, and Offline Sheet views; render a dismissible `Concentrating: <Spell> [×]` chip in `render_character_header_card`; add `handle_dnd5e_post_damage_effects` invoked across attack hit, direct damage, save damage, and GM/token HP delta paths (adding zero-HP death-save failures, clearing concentration at `0 HP`, or auto-queuing a `CON` save with `DC = max(10, floor(damage / 2))` and `concentration_check: true`); update `resolve_pending_save_for_actor` to resolve `MAINTAINED`/`BROKEN`; verify with `cargo check -p atelier-app`.

## 6. Standalone Vault & Offline Sheet Self-Healing

- [x] 6.1 Update `execute_standalone_sheet_action` in `crates/atelier-app/src/main.rs` to apply direct `healing_formula` actions via `resolve_healing_against_sheet`, mark `mutated = true` so Vault/Offline callers persist updates (clearing death saves from `0 HP` and triggering D&D Beyond outbound sync in Vault); verify with `cargo check -p atelier-app`.

## 7. Integration Tests & Full Verification

- [x] 7.1 Add `atelier-app` tests covering `death_save` outcomes (Host, Remote Player, Vault, Offline Sheet, and DDB outbound sync), heal-from-zero reset and damage-at-zero failures (skipping untracked monsters and non-`dnd5e`), `hit_die_recovery` (normal, clamping, empty rejection), remote `initiative` check sync, concentration set/replace/chip-drop/Long-Rest-clear/damage-CON-save/0-HP-drop, and standalone Vault/Offline self-healing; run `RUSTFLAGS="-D warnings" cargo test -p atelier-core -p atelier-app` and `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features` and confirm all pass with zero warnings.
