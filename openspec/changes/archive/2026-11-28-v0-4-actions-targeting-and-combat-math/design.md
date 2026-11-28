# Design

## Combat & Action Architecture

`atelier_core::combat` isolates all action extraction and HP resolution math cleanly from rendering and networking:

1. **Structured Actions (`SheetAction`)**:
   - Unified representation extracted from character sheet arrays (`sheet_attacks`, `sheet_spells`, `sheet_features`) and creature statblock arrays (`actions`, `bonus_actions`, `reactions`, `legendary_actions`, `traits`).
   - Dynamic bonuses (`attack_bonus`, `save_dc`) fall back to system pack derived values (`spell_attack_bonus`, `spell_save_dc`, `melee_attack_bonus`, `ranged_attack_bonus`) when not hardcoded on the entry.
2. **Damage & Healing Resolution**:
   - `resolve_damage_against_sheet` processes each `DamagePacket` independently: optional save-half (`amount / 2`), then immunity (`0`), then mutual resistance+vulnerability cancellation (`1x`), resistance (`amount / 2`), or vulnerability (`amount * 2`). The summed total is absorbed by `temp_hp` first and overflows into `hp`.
   - `resolve_healing_against_sheet` heals `hp` up to `max_hp`.
3. **Saving-Throw Contests & Auto-Apply**:
   - Executing a save-based action rolls damage once, logs the pending DC + damage summary, and pushes a per-target `OppositionChallenge` carrying `pending_save: Some(PendingSaveEffect { ... })`.
   - When the target (PC player or GM responder) triggers the save roll against that queued challenge, `resolve_pending_save_for_actor` compares `save_outcome.total >= challenge.target`, applies full or half damage via `resolve_damage_against_sheet`, updates SQLite + `TokenHealthBar` + P2P broadcasts, and logs a privacy-safe audit summary (without disclosing unowned NPC/Monster remaining HP).
4. **Public Targets & Issue #69 Contest Routing**:
   - `compute_public_targets` exposes only owned/shared PCs and actors represented by a `visible_to_players == true` token on the active scene, keeping hidden monsters private.
   - `OppositionChallenge.target_is_gm` separates player-initiated `"GM (General)"` contests from GM-raised `"All Characters"` challenges so `"GM (General)"` routes strictly to the GM queue without cluttering other player sheets.
   - The GM `Opposition Queue` displays an inline responder picker (`GM Opposition` or any NPC/Monster actor) with one-click `Answer` / `Roll <ABILITY> Save`.
