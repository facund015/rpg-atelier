# Design

## Context

See `proposal.md` for motivation. In `crates/atelier-app/src/main.rs`, `render_local_character_vault` and the live session drawer both share `render_character_header_card` and `render_character_sheet_body`, while `render_offline_draft_editor` still calls `render_pack_sections_with_derived` directly and handles only `TraitRemoveTarget::OfflineActor`.

## Goals / Non-Goals

**Goals:**
- Bring the Offline Sheet editor to full UI and interaction parity with the Character Vault sheet editor by reusing the existing shared sheet renderer and action execution logic.
- Keep `SavedLobbiesStore` draft persistence (`dirty`, `base_rev`, `Discard Draft`, reconnect conflict resolution) intact.
- Allow applying Compendium Browser entries directly to open Offline Sheet drafts.

**Non-Goals:**
- Changing `SavedLobbiesStore`, `CachedPlayerActor`, P2P reconnect sync, or Vault character linking logic.
- Changing `openspec/changes/general-settings/` or `openspec/changes/compact-launcher-campaigns-and-lobbies/`.

## Decisions

1. **Reuse `render_character_header_card` and `render_character_sheet_body` with `id_scope = "offline"` and `is_standalone_vault = true`**
   - All five `ctx.is_standalone_vault` branches in `main.rs` (direct creature HP edit, hiding live GM challenge target notes, hiding `"Push roll as Contest"`, hiding campaign `"Targets:"`, hiding GM `"+ Coins"`) match disconnected offline editing accurately.
   - Add `id_scope == "offline"` alongside `"live"` and `"vault"` in `should_skip_pack_section` so D&D 5e hides legacy raw `"identity"` and `"spellcasting"` pack sections replaced by the unified header and spellcasting cards.
   - Derive `edition` from `cached_pack.pack.manifest.config.get("edition").and_then(|v| v.as_str())`, format `meta_badge` as `"{system} [· {edition}] · rev {base_rev}"`, and resolve optional `portrait_tex` from any active-profile Vault character linked to `(lobby_id, actor.actor_id)`.

2. **Extract `execute_standalone_sheet_action` from `execute_vault_action`**
   - Move uses-decrement, spell-slot planning/spending, upcast resolution, and attack/save/damage/healing roll formatting into `execute_standalone_sheet_action(&mut self, name, sheet_json, action, preferred_slot_level, preferred_slot_is_pact) -> Option<(String, bool)>`.
   - `execute_standalone_sheet_action` sets `self.status_message` and returns `Some((updated_sheet_json, mutated))` on success or `None` when blocked by exhausted uses/slots.
   - `execute_vault_action` wraps it to persist to `character_vault` and notify DDB outbound sync; `execute_offline_draft_action` wraps it to persist to `saved_lobbies.update_actor_draft`. Both clear `self.standalone_sheet_cache = None` on mutation.

3. **Two-card chrome matching the Character Vault editor**
   - Card 1 (navigation/context): `Back` button, `Offline Character Sheets — {lobby.campaign_name}`, right-aligned `Discard Draft` (when dirty) + `Unsynced Draft` / `Base rev N`, and compact `Character` `ComboBox` selector.
   - Card 2 (`ui.add_space(12.0)`): `render_character_header_card` and `render_character_sheet_body`, with a pack-compile-error fallback mirroring Vault's `Err(err)` arm.
   - Clear `self.standalone_sheet_cache = None` on edits, actions, rests, uses resets, action removal, and `Discard Draft`.

4. **Compendium Browser offline target (`CompendiumApplyTarget::OfflineActor`)**
   - Add `CompendiumApplyTarget::OfflineActor { lobby_id: String, actor_id: i64 }` and `add_compendium_entry_to_offline_actor(&mut self, lobby_id: &str, actor_id: i64, pack_id: &str, entry: &CompendiumEntry) -> bool`, reusing `apply_entry_to_sheet` + `saved_lobbies.update_actor_draft` + `self.standalone_sheet_cache = None`.
   - In `render_compendium_browser_modal`, when `!has_campaign && self.offline_draft_lobby_id.is_some()`, populate compatible targets from the active offline lobby (filtered by system compatibility against `entry_system_id`), default to `self.offline_selected_actor_id`, track selection with `compendium_browser_target_offline_actor_id: Option<i64>` (cleared on lobby/campaign transitions), and apply via `CompendiumApplyTarget::OfflineActor`. Outside Offline Sheet editing, keep existing Vault target behavior unchanged.

## Risks / Trade-offs

- [Stale derived cache after `Discard Draft` or Compendium apply] → Mitigation: unconditionally set `self.standalone_sheet_cache = None` on every draft mutation, discard, and compendium apply.
- [System edition missing in older saved lobbies without `system_config`] → Mitigation: fall back cleanly to `edition: None` and `meta_badge` without edition suffix, matching `vault_character_system_badge`.
- [Offline action rolls have no live campaign combat log] → Mitigation: report full roll summaries in `self.status_message`, matching Character Vault behavior.
