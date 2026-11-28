## Why

During combat encounters, groups currently track turn order and round counts externally in chat or scratchpads, without linking turns to scene tokens or actor stats. Phase 4 adds a campaign-synced Initiative Tracker stored in SQLite (schema v13) and replicated privacy-safely over P2P so GMs and players share a live turn order, roll initiative from character/creature sheets, step turns and rounds cleanly, and see the active combatant highlighted on the battlemap.

## What Changes

- Bump campaign SQLite schema from v12 to v13 (`initiative_state` and `initiative_entries` tables) and add `InitiativeEntry`, `InitiativeState`, and `CampaignStore::save_initiative` in `crates/atelier-core/src/campaign.rs`.
- Add `ClientRequest::RollActorInitiative` and `ServerBroadcast::InitiativeUpdated` in `crates/atelier-net` with server-side actor ownership checks and `sanitize_for_players` filtering so hidden enemies or hidden tokens never leak to player clients.
- Highlight the active combatant's token on the battlemap canvas (`CanvasState.active_turn_token_id`) with a distinct outer halo and `TURN` badge pill in `crates/atelier-app/src/canvas.rs`.
- Add the `Initiative` drawer tab, pinned active-turn banner with round counter and GM quick-stepping, batch/individual enrollment, stat-driven initiative rolls, inline GM controls, and player `Roll Initiative` button in `crates/atelier-app/src/main.rs`.

## Impact

- Modified: `crates/atelier-core/src/campaign.rs`, `crates/atelier-net/src/protocol.rs`, `crates/atelier-net/src/session.rs`, `crates/atelier-app/src/canvas.rs`, `crates/atelier-app/src/main.rs`.
- SQLite schema migration v12 -> v13 adds `initiative_state` and `initiative_entries` tables.
- Cloudless and offline-first: all encounter order state persists in the local `.sqlite` campaign file and syncs peer-to-peer when hosting.
