## MODIFIED Requirements

### Requirement: Synchronize character actors and enforce peer ownership under GM authority
The system SHALL include any persisted `system_config` and visibility-filtered `opposition_queue` in `CampaignSnapshot`, broadcast privacy-filtered `ChallengeQueueUpdated` updates, replicate actor state privately per owner peer (`owner_peer_id == Some(peer_id)`) or publicly when assigned to `"Everyone"` (`*`), accept optional Contest flags (`push_as_contest`, `contest_target_actor_id`) on `RollActorCheck` from authorized peers, and dequeue resolved targeted challenges while routing beat-target Contest replies safely under GM authority.

#### Scenario: Player creates, views, updates, and rolls private characters while other players' sheets stay hidden
- **WHEN** a player creates a character, receives targeted or open opposition challenges, pushes an authorized actor check as a Contest, or is assigned an actor by the GM while another peer owns a different actor and attempts unauthorized edits or private targeting
- **THEN** the host delivers `system_config`, actor state, and private-actor opposition challenges only to owning peers (plus `"All"` challenges to all peers), assigns ownership strictly from `PeerInfo.id`, routes replies against queued challenges back to `source_actor_id` when beating target while falling back inaccessible remote target hints to open visibility, and rejects unauthorized edits or rolls cleanly
