# Design: Standalone Offline Character Vault & Persistent Campaign Linking

## Context

`crates/atelier-core/src/profiles.rs` stores switchable user profiles (`user_profiles.json`), and `crates/atelier-net` already persists `CachedPlayerActor` offline drafts (`v0-2-offline-character-drafts`) with `base_rev`, `SubmitActorDraft`, `gm_only` sanitization, and GM three-way conflict resolution (`DEC-009`). However, players cannot create characters before joining a campaign or reuse/sync a standalone local character across sessions.

## Goals / Non-Goals

**Goals:**
- Persist standalone local characters per `profile_id` inside `<data_dir>/character_vault.json` (or per-profile JSON directory) using existing `serde_json` and `SystemPack` manifest assembly.
- Allow offline character editing with live Rhai derived-stat evaluation and optional compendium entry insertion (`v0-3-external-compendium-packs`), while working completely standalone if no compendium is mounted.
- Support a **persistent link** between a `LocalCharacter` and a campaign actor (`CampaignLink { lobby_id, campaign_name, actor_id, last_synced_rev, last_synced_name, last_synced_sheet_json }`).
- Reuse the existing `SubmitActorDraft` / `ResolveDraftConflict` pipeline in `atelier-net` so persistent linking introduces zero parallel authority paths.
- Let GMs locally import vault characters directly into their open SQLite campaign as PCs/NPCs.

**Non-Goals:**
- Syncing a single local character automatically to multiple campaigns at once without explicit user push/pull (one active link per campaign; user chooses when to push or pull).
- Cloud character storage or cross-device sync servers (`REQ-005`).

## Decisions

1. **Vault Storage Model (`crates/atelier-core/src/character_vault.rs`)**:
   - Store `LocalCharacter` records keyed by UUID/random hex ID and filtered by `profile_id`.
   - Embed the resolved `manifest_json`, `system_id`, `setup_selection`, `edition` (extracted from `_config.edition` if present), `sheet_json`, and `compendium_snapshots` directly in the local character record so it opens cleanly offline even if packs change later.
   - Maintain a `links: Vec<CampaignActorLink>` list keyed by `(lobby_id, actor_id)` so one character can retain link history safely, with explicit `Push` and `Pull` actions.
2. **Compatibility Guard**:
   - Linking requires `local.system_id == campaign.system_id` and matching `_config.edition` (treating missing edition on legacy `"dnd5e"` campaigns as `"2014"`).
3. **Sync Lifecycle (Reusing `DEC-009`)**:
   - **Initial Link**:
     - Bind to an existing owned actor: user chooses either "Push local vault -> campaign actor" (sends `SubmitActorDraft` against current actor `rev`) or "Pull campaign actor -> local vault" (updates local sheet and records `last_synced_rev`).
     - Or "Create owned actor from vault": sends `CreateActorFromVault` / `UpsertActor` (creating an actor owned by `PeerInfo.id` with sanitized fields) and stores the returned `(actor_id, rev)` in `CampaignActorLink`.
   - **Subsequent Sessions**:
     - Compare `local_dirty` (diff against `last_synced_sheet_json`) and remote `actor.rev` vs `last_synced_rev` to derive status: `Synced`, `Local Ahead`, `Campaign Ahead`, or `Diverged`.
     - On lobby connect or local campaign open, linked characters auto-sync cleanly: `Local Ahead` (and on P2P connect, `Diverged`) submits `SubmitActorDraft` through GM authority (`DEC-009`), while `Campaign Ahead` auto-pulls canonical updates into the local vault. During active sessions, live `ActorUpserted` and GM edits mirror into clean linked vault characters automatically.
     - Explicit `Push to Campaign` and `Pull to Vault` remain available to resolve `Diverged` states or force-resync on demand.

## Risks / Trade-offs

- **Risk**: Divergent sheet fields when a campaign uses different optional `setup` modules than the standalone character (e.g., Cortex custom modules).
  - **Mitigation**: Warn on `setup_selection` mismatch before linking, merge matching field IDs cleanly, and preserve unmapped extra fields in `sheet_json` without silent deletion.
- **Risk**: Confusion between existing `CachedPlayerActor` drafts and new `LocalCharacter` vault entries.
  - **Mitigation**: When a campaign actor is linked to a vault character, show a single unified sync badge and edit surface in the Characters drawer rather than two competing draft editors.
