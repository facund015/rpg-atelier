# initiative-tracker Specification

## Purpose

Defines campaign-synced encounter turn order and round tracking in SQLite (schema v13), privacy-filtered P2P synchronization, owner-authorized player initiative rolling and end-turn actions, Initiative drawer UI and active-turn banner, and battlemap active-turn token highlighting.

## Requirements

### Requirement: Persist and manage encounter turn order in campaign storage
The system SHALL persist encounter state (`active`, `round`, `active_entry_id`) and ordered `InitiativeEntry` records in SQLite schema v13 (`initiative_state`, `initiative_entries`), sort entries by score desc, tiebreaker desc, sort order asc, and id asc, advance or rewind turns across round boundaries via `step_next_turn` and `step_prev_turn`, and clean up references cleanly when tokens or actors are deleted.

#### Scenario: Migrating a v12 campaign and persisting sorted encounter rounds
- **WHEN** an existing schema v12 campaign database is opened and encounter entries with ties are saved, sorted, and stepped past the final combatant
- **THEN** `CampaignStore` migrates cleanly to schema v13, wraps to round `2` pointing to the top-ranked entry, and reloads the exact `InitiativeState` across reopen

### Requirement: Sync encounter state over P2P while hiding hidden enemies from players
The system SHALL broadcast authoritative `ServerBroadcast::InitiativeUpdated` updates, accept owner-authorized `ClientRequest::RollActorInitiative` requests and active-turn owner-authorized `ClientRequest::EndActorTurn` requests from connected players, and sanitize both welcome snapshots and live broadcasts with `sanitize_for_players` so entries marked `hidden_from_players` or linked to hidden tokens are never sent to player peers.

#### Scenario: Rolling player initiative over P2P while a hidden monster holds an active turn
- **WHEN** the GM starts an encounter with a hidden monster (`visible_to_players = false`) and a player sends `ClientRequest::RollActorInitiative` for their owned character
- **THEN** the host rolls initiative from the character's stats, persists and broadcasts the updated tracker with the hidden monster omitted and `active_entry_id == None` (showing `"Hidden Turn"` while preserving `round`) on player clients

#### Scenario: Player ending their own active combatant's turn
- **WHEN** an owned player character holds the active turn in the Initiative Tracker and the owning player clicks `End Turn` (sending `ClientRequest::EndActorTurn`)
- **THEN** the host verifies ownership and active-turn status, advances to the next combatant (ignoring out-of-turn or duplicate requests), persists SQLite state, and broadcasts the updated turn order over P2P

### Requirement: Render Initiative Tracker UI and highlight the active turn token on the battlemap
The system SHALL provide an `Initiative` drawer tab with GM encounter controls (start/end, prev/next, roll all, sort, clear, batch enrollment, custom entries, inline score editing, visibility toggle) and player `Roll Initiative` action, display a pinned active-turn round banner across drawer tabs when active, and highlight the active combatant's active-scene token with an outer halo and `"TURN"` badge on the battlemap canvas.

#### Scenario: Enrolling scene combatants, rolling from stats, stepping turns, and highlighting the active token
- **WHEN** the GM clicks `+ Scene Tokens`, starts the encounter, and steps turns in the Initiative tab or pinned banner
- **THEN** enrolled actors receive stat-based initiative rolls ordered cleanly, the active combatant's row is highlighted in the tracker, and `CanvasState.active_turn_token_id` draws a highlight halo and `"TURN"` badge on that token on the battlemap
