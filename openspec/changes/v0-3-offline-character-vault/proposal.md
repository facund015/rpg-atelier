# Proposal

## Why

Existing offline character drafts (`v0-2-offline-character-drafts`) only allow players to edit cached copies of actors after joining a hosted campaign at least once. Players need to build and maintain standalone characters completely offline using their chosen RPG system and loaded local compendium packs, and then persistently link those local characters to campaign actors with GM-approved synchronization across sessions.

## What Changes

- Add a profile-scoped local **Offline Character Vault** store in `atelier-core` persisting standalone characters (`id`, `profile_id`, `name`, `system_id`, `system_selection` / `edition`, `manifest_json`, `sheet_json`, optional compendium entry snapshots, revision metadata, and campaign link records) locally on disk without cloud storage.
- Add an offline Character Builder and Roster UI inside the `Player / Co-GM` Launcher allowing players to create, edit, duplicate, and delete standalone characters per system pack and edition, pulling options from loaded local compendium packs with manual freeform fallback.
- Add a **persistent campaign link** (`local_character_id` <-> `(campaign_id, actor_id)`) allowing a player (or GM locally) to bind a vault character to an assigned campaign actor matching `system_id` and edition, push local updates to the campaign, and pull canonical campaign updates back into the local vault.
- Route player push operations through the existing GM-authoritative `SubmitActorDraft` and three-way conflict resolution workflow (`DEC-009`), preventing unauthorized edits, `gm_only` tampering, or cross-system mismatches.

## Capabilities

### New Capabilities
- `offline-character-vault`: Profile-scoped standalone offline character creation, local persistence, compendium-assisted sheet editing, and persistent campaign link state management.

### Modified Capabilities
- `desktop-shell`: Add `Local Characters` roster and builder workspace to the `Player / Co-GM` Launcher and add link/push/pull controls in the live session Characters drawer.
- `p2p-lobby`: Extend owned-actor synchronization to support linking a standalone local character to a campaign actor and pushing/pulling revisions through existing GM ownership checks and conflict resolution.

## Impact

- New module `crates/atelier-core/src/character_vault.rs` (persisted alongside `user_profiles.json` under the managed user data directory)
- `crates/atelier-core/src/system_pack.rs` (reused for standalone sheet assembly and Rhai evaluation offline)
- `crates/atelier-net/src/protocol.rs` and `crates/atelier-net/src/session.rs` (link-aware draft push/pull handling and campaign actor request/bind flow)
- `crates/atelier-app/src/main.rs` (`Local Characters` Launcher workspace, character builder UI, and persistent sync controls)
