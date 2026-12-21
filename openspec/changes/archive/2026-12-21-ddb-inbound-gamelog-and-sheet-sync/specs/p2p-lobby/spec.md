## ADDED Requirements

### Requirement: Accept and deduplicate external roll log submissions under GM authority
The host SHALL accept `ClientRequest::SubmitExternalRoll` containing a bounded `event_id`, optional `actor_id`, `actor_name`, `summary`, and `source` without credentials or third-party user IDs. The host SHALL validate non-blank bounded fields, verify `is_actor_owner` when `actor_id` is set, and deduplicate incoming `event_id` values across GM-observed and peer-submitted rolls in a bounded set before persisting and broadcasting `ServerBroadcast::LogAppended`.

#### Scenario: Deduplicating a shared external roll across GM and owning peer
- **WHEN** the GM host observes an external roll with `event_id` `evt-101` over its own Game Log connection and the owning player peer also submits `SubmitExternalRoll` with `event_id` `evt-101`
- **THEN** the host records and broadcasts `ServerBroadcast::LogAppended` exactly once for `evt-101` and ignores the duplicate cleanly

#### Scenario: Rejecting unauthorized or malformed external roll submissions
- **WHEN** a connected peer submits `SubmitExternalRoll` for an `actor_id` it does not own, or with blank or oversized `event_id`, `actor_name`, `summary`, or `source` fields
- **THEN** the host rejects the request with `ServerBroadcast::Rejected` and appends nothing to the campaign log
