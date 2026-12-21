## ADDED Requirements

### Requirement: Synchronize campaign metadata updates and targeted authoritative roll results
The system SHALL broadcast updated campaign metadata to all connected peers whenever the GM updates the D&D Beyond campaign link live (and include it in `Welcome` for joining peers). When a `"dnd5e"` campaign is linked and the host evaluates a remote player's roll, the host SHALL deliver the structured authoritative roll result exclusively to the initiating peer without including credentials or third-party user IDs.

#### Scenario: GM linking or unlinking a campaign replicates live metadata to all peers
- **WHEN** the GM links or unlinks `ddb_campaign_id` while players are connected to the hosted lobby
- **THEN** every connected peer receives `CampaignMetadataUpdated` and updates its local snapshot metadata, and any peer joining afterward receives the same `ddb_campaign_id` in `Welcome`

#### Scenario: Remote player roll delivers authoritative roll payload only to the initiating peer
- **WHEN** player peer A submits a roll, check, action, or initiative request in a linked `"dnd5e"` campaign while player peer B is also connected
- **THEN** the host evaluates the dice authoritatively and routes `RollFulfilled` exclusively to peer A with exact die faces and total, containing no credentials or D&D Beyond user IDs, while peer B receives no `RollFulfilled` message
