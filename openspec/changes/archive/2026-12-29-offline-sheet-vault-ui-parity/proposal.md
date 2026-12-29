# Proposal

## Why

The Launcher `Offline Sheet` editor (`render_offline_draft_editor` in `crates/atelier-app/src/main.rs`) still uses the legacy single-column `render_pack_sections_with_derived` renderer with a raw `Name` text input and handles only trait deletion. Meanwhile, the Character Vault (`render_local_character_vault`) and live session drawer share the unified header, two-column responsive sheet layout, checks and rolls, actions, unified spellcasting, rests, defenses, inventory with passive bonuses, currency, and Compendium Browser apply controls. Updating the Offline Sheet to reuse that shared Character Vault sheet UI eliminates UI drift and brings offline draft editing up to parity.

## What Changes

- Migrate `render_offline_draft_editor` to the Character Vault's two-card layout: a top navigation and context card (`Back`, campaign title, `Character` selector, `Unsynced Draft` / `Base rev N`, and `Discard Draft`) above a sheet card hosting `render_character_header_card` and `render_character_sheet_body` (two-column responsive layout with pack-compile-error fallback).
- Add `"offline"` to `should_skip_pack_section` so D&D 5e offline drafts avoid rendering duplicate raw `identity` and `spellcasting` pack sections alongside the unified header and spellcasting cards.
- Extract a shared `execute_standalone_sheet_action` helper from `execute_vault_action` so Character Vault sheets and Offline Sheet drafts share action rolls, uses tracking, spell slot spending, upcasting, rests, uses reset, action removal, and check rolls.
- Extend the Compendium Browser (`CompendiumApplyTarget`) so opening `Browser` while editing an Offline Sheet defaults to and applies compatible entries directly to the selected offline draft character.
- Display a linked Vault character's portrait texture in the Offline Sheet header when the active profile has a Vault link for `(lobby_id, actor_id)`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-shell`: Update the Launcher `Offline Sheet` editor to render cached characters with the unified Character Vault sheet UI and support applying Compendium Browser entries to open offline drafts.

## Impact

- Affected code: `crates/atelier-app/src/main.rs` (shared standalone action helper, `render_offline_draft_editor`, `should_skip_pack_section`, `CompendiumApplyTarget` offline branch, and headless UI tests).
- No changes to `SavedLobbiesStore` / `CachedPlayerActor` persistence format, SQLite schema, P2P conflict resolution protocol, or `vault/` architectural decisions.
- Out of scope: modifying `openspec/changes/general-settings/` or `openspec/changes/compact-launcher-campaigns-and-lobbies/`.
