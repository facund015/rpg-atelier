# Spec Delta

## ADDED Requirements

### Requirement: Replicate character-derived compendium snapshots under GM authority
When a GM hosts a lobby, the host SHALL reconcile `campaign-characters` snapshots after every accepted remote or local PC mutation, broadcast only changed or newly added upserts and orphaned deletions via existing snapshot messages, and include the current derived snapshot set in `Welcome` for joining peers. Monster and NPC mutations SHALL never publish or broadcast character-derived snapshots.

#### Scenario: Remote PC creation, edit, or draft push broadcasts reconciled derived snapshots
- **WHEN** a connected player creates a PC, updates its sheet, or pushes an accepted offline draft containing a new spell `Arc Bolt` and later removes `Arc Bolt`
- **THEN** the GM host persists and broadcasts `CompendiumSnapshotUpserted` for `Arc Bolt`, delivers it in `Welcome` to newly joining peers, and broadcasts `CompendiumSnapshotDeleted` once no campaign PC carries `Arc Bolt`

#### Scenario: GM monster and NPC mutations do not replicate derived entries to players
- **WHEN** the GM spawns, edits, or deletes a `monster` or `npc` actor while players are connected
- **THEN** no `campaign-characters` snapshot is created, updated, or broadcast for that actor's abilities or items
