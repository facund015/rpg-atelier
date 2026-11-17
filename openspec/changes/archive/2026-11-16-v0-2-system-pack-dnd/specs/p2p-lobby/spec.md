# Spec Delta

## ADDED Requirements

### Requirement: Synchronize character actors and enforce peer ownership under GM authority
The system SHALL replicate actor creation, sheet edits, owner assignment, and deletion across connected peers while permitting connected players to modify or trigger character-sheet rolls only for actors assigned to their authenticated peer identifier (`PeerInfo.id`).

#### Scenario: Player updates and rolls from their assigned character while unauthorized edits are rejected
- **WHEN** a Game Master assigns an actor's `owner_peer_id` to a connected player's persistent `PeerInfo.id`, and that player updates a sheet field or triggers an actor roll, while another client attempts to edit an unassigned or other player's actor or create/delete actors
- **THEN** the host persists and broadcasts updates for the assigned player's own actor, logs scripted roll results under the actor name, and rejects unauthorized actor creation, deletion, or unowned sheet edits cleanly
