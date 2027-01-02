# Spec Delta

## MODIFIED Requirements

### Requirement: Sync encounter state over P2P while hiding hidden enemies from players
The system SHALL broadcast `ServerBroadcast::InitiativeUpdated`, accept owner-authorized `RollActorInitiative`, `RollActorCheck` (`action_id: "initiative"`), and active-turn `EndActorTurn` requests from players, and filter entries marked `hidden_from_players` or linked to hidden or fog-occluded non-PC active-scene tokens via `sanitize_for_players`.

#### Scenario: Rolling player initiative over P2P while a hidden monster holds an active turn
- **WHEN** the GM starts an encounter with a hidden monster (`visible_to_players = false`) and a player sends `ClientRequest::RollActorInitiative` for their owned character
- **THEN** the host rolls initiative from the character's stats, persists and broadcasts the updated tracker with the hidden monster omitted and `active_entry_id == None` (showing `"Hidden Turn"` while preserving `round`) on player clients

#### Scenario: Player ending their own active combatant's turn
- **WHEN** an owned player character holds the active turn in the Initiative Tracker and the owning player clicks `End Turn` (sending `ClientRequest::EndActorTurn`)
- **THEN** the host verifies ownership and active-turn status, advances to the next combatant (ignoring out-of-turn or duplicate requests), persists SQLite state, and broadcasts the updated turn order over P2P

#### Scenario: Remote player initiative check syncs into an active or enrolled tracker
- **WHEN** a remote player executes an `initiative` check from `Checks & Rolls` while the encounter is active or their character is already enrolled in the Initiative Tracker
- **THEN** the host receives `action_id: Some("initiative")` on `RollActorCheck`, updates or enrolls the character's initiative entry with the rolled total and tiebreaker, persists SQLite state, and broadcasts `InitiativeUpdated` to connected peers

#### Scenario: Fog-occluded enemy tokens stay hidden from player initiative until revealed
- **WHEN** an active scene has Fog of War enabled and an unowned enemy token `Cave Stalker` sits inside an unrevealed fog region while an owned PC `Kestrel` sits in fog as well
- **THEN** `InitiativeUpdated` omits `Cave Stalker` for standard players (showing `"Hidden Turn"` if active) while keeping `Kestrel` in turn order, and includes `Cave Stalker` once its position is revealed
