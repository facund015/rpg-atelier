# Design: Offline Character Drafts & Conflict Resolution (`v0-2-offline-character-drafts`)

## Authority & Revision Model
- Canonical `actors` rows carry `rev INTEGER NOT NULL DEFAULT 1` starting in SQLite schema v6 (`SCHEMA_VERSION = 6`).
- Every `update_actor` write increments `rev = rev + 1` and returns the updated `ActorRecord.rev`.
- Legacy snapshots lacking `rev` decode cleanly via `#[serde(default = "default_actor_rev")]` defaulting to `1`.

## Local Player Draft Cache (`SavedLobbiesStore`)
- `SavedLobby` stores optional `system_id`, `system_config`, and `cached_actors: Vec<CachedPlayerActor>` (defaulting cleanly when upgrading existing `saved_lobbies.json` files).
- On `ClientConnected`, the player client snapshots only actors strictly owned by `local_peer_id` (`actor.owner_peer_id.as_deref() == Some(local_peer_id)`) so offline drafts never expose shared `"*"` NPCs or other players' sheets.
- Any already-dirty `CachedPlayerActor` is preserved across initial welcome caching and automatically submitted to the GM host as `ClientRequest::SubmitActorDraft`.
- Live `ActorUpserted` and `ActorDeleted` broadcasts keep the cached base aligned once connected.

## Host Conflict Detection & 3-Way Merge
- Host checks strict actor ownership (`actor.owner_peer_id == Some(peer_id)`) and sanitizes incoming draft sheets so `gm_only` fields remain untouched.
- Fast-forward: if `existing.rev == base_rev` or canonical state matches `(base_name, base_sheet_json)`, host commits the draft directly (`store.update_actor`) and broadcasts `ActorUpserted`.
- Conflict: otherwise, host stores `PendingDraftConflict` for GM review with:
  - **Accept Draft**: apply sanitized draft name/sheet.
  - **Merge (3-Way)**: start from current server sheet and overlay non-`gm_only` keys whose draft values differ from `base_sheet_json` (with draft name taking priority when edited relative to base).
  - **Reject**: keep canonical server name/sheet and re-save (`rev + 1` + broadcast `ActorUpserted`) so client caches clear `dirty`.
