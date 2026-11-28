## Context

Phase 3 added structured sheet actions, targeting, damage/healing math, and saving-throw contest resolution. `CampaignSnapshot` already carries actors, tokens, scenes, public targets, and runtime opposition queues, and `SystemConfigRecord` / `SystemPack` (`dnd5e`, `cortex`) expose an `"initiative"` roll action derived from sheet attributes (`dex_mod`, misc bonuses, advantage/disadvantage). Token player visibility (`visible_to_players`) is enforced server-side in `atelier-net::session::snapshot_for_peer` and `broadcast_server_message`.

## Goals / Non-Goals

- **Goals**:
  - Persist encounter active flag, current round, active entry ID, and ordered `InitiativeEntry` rows across campaign reopen (`SCHEMA_VERSION = 13`).
  - Support one-click GM enrollment (`+ Scene Tokens`, `+ All PCs`, individual actor picker, custom non-actor entries) and stat-based initiative rolling (`roll_actor_initiative_values`), plus player-initiated initiative rolls over P2P (`ClientRequest::RollActorInitiative`).
  - Sort entries deterministically (`initiative` desc -> `tiebreaker` desc -> `sort_order` asc -> `id` asc), step turns forward/backward across round boundaries, and keep manually edited values stable until sorted.
  - Filter hidden initiative entries (`hidden_from_players == true` or linked to a hidden token) out of player snapshots and broadcasts while preserving active/round banner context (`Hidden Turn` when the active entry is hidden).
  - Highlight the active turn's linked token on the active scene battlemap canvas.
- **Non-Goals**:
  - Custom condition timers/duration auto-ticking on turn advance (out of scope for this change).
  - Pathfinder-specific initiative rules (out of scope per project focus).

## Decisions

1. **Dedicated relational tables (`initiative_state`, `initiative_entries`) in SQLite v13**: Storing structured entries cleanly in relational columns makes transactional saves, `delete_token` (`SET token_id = NULL`), and `delete_actor` cleanup straightforward and keeps snapshot reloads deterministic. Monotonic positive IDs are preserved across saves so `active_entry_id` stays valid across edits and re-sorts.
2. **Authoritative host filtering via `InitiativeState::sanitize_for_players`**: Both `snapshot_for_peer` and `ServerBroadcast::InitiativeUpdated` strip hidden entries using `hidden_from_players` plus active-scene token `visible_to_players`. If the currently active entry is hidden, `active_entry_id` is cleared to `None` for peers while keeping `active = true` and `round` intact so players see `"Hidden Turn"` without revealing hidden enemy names or scores.
3. **Drawer layout & pinned banner**: `DrawerTab` expands to `Play`, `Initiative`, and `Characters` for GMs (3 columns) and `Characters` / `Initiative` for remote players (2 columns, preserving `Characters` as initial tab on connect). When an encounter is active, a compact pinned banner above the tab bar surfaces `Round N`, the active combatant, and GM quick-step `<` / `>` buttons regardless of active drawer tab.
