# Proposal: Offline Character Drafts & Conflict Resolution (`v0-2-offline-character-drafts`)

## Why
Players need to inspect and prepare changes on their own character sheets between sessions without the Game Master's desktop host being online, while preserving the GM client's SQLite database as canonical campaign authority per `DEC-009`.

## What Changes
- **Campaign Storage (`campaign-storage`)**: Add monotonic per-actor revision counter (`rev`) and automatic schema v6 migration so edits can be compared accurately against synced base revisions.
- **Networking & Local Cache (`p2p-lobby`)**: Cache the player's owned characters (`owner_peer_id == local_peer_id`) and campaign system configuration inside `SavedLobby`, add `ClientRequest::SubmitActorDraft` / `NetEvent::RemoteSubmitActorDraft` enforced strictly per owner, fast-forward non-conflicting drafts on reconnect, and queue conflicting drafts for GM resolution.
- **Desktop Shell (`desktop-shell`)**: Add an offline character draft editor in the Player Launcher for cached lobby sheets and a GM conflict review card (`Accept Draft`, `Merge (3-Way)`, `Reject`).
