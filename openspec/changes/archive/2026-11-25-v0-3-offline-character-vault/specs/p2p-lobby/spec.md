## ADDED Requirements

### Requirement: Synchronize persistently linked offline vault characters under GM authority
The system SHALL allow an authenticated player to bind a local vault character to an actor strictly owned by their peer ID (or request a new owned actor populated from the vault character), and SHALL automatically submit offline linked updates on reconnect (and process explicit `Push` updates) through `SubmitActorDraft` against `last_synced_rev` with `gm_only` sanitization, fast-forward on matching revisions, and GM three-way conflict resolution on diverged revisions.

#### Scenario: Pushing a linked offline vault character update on reconnect
- **WHEN** a strict actor owner edits their linked local vault character offline and reconnects to the hosted lobby (or triggers `Push`) against `last_synced_rev`
- **THEN** the client submits the linked draft automatically, and the host verifies peer ownership and `system_id` compatibility, strips `gm_only` fields, fast-forwards and broadcasts `ActorUpserted` if canonical `rev == last_synced_rev`, or queues a host conflict for GM accept, merge, or reject if canonical `rev` has advanced
