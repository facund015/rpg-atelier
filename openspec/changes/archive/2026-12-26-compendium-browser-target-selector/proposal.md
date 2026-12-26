# Proposal

## Why

In the Compendium Browser, `Add to Character` currently applies entries only to the single character selected behind the modal (`selected_actor_id` in a campaign or `local_vault_selected_id` in the Character Vault). When distributing items, spells, or features across multiple characters, users have to close the browser, switch the active character sheet, and reopen the browser each time.

## What Changes

- Fuse target selection into a split primary button labeled `Add to <target>` with a flush dropdown arrow extension on its far right inside both `Installed Packs` and `Campaign Snapshots` preview action bars in `render_compendium_browser_modal`.
- Track browser-scoped target state (`compendium_browser_target_actor_id: Option<i64>` and `compendium_browser_target_vault_id: Option<String>`) initialized to follow the user's current selection when the browser opens and preserved while switching entries or tabs inside the browser.
- Refactor apply helpers into explicit target methods (`add_compendium_entry_to_actor` and `add_compendium_entry_to_vault_character`), keeping `add_compendium_entry_to_selected_character` and `add_compendium_entry_to_selected_vault_character` delegating cleanly.
- Filter target options to editable campaign actors (with non-PC kind tags and duplicate-name disambiguation) inside a campaign, or compatible Character Vault characters outside a campaign.
- Fall back cleanly to the default writable target if the chosen target is deleted, becomes non-editable, or is incompatible.

## Capabilities

### New Capabilities
- None.

### Modified Capabilities
- `desktop-shell`: Replace the plain `Add to Character` button with a fused `Add to <target>` split button and dropdown arrow extension across campaign and Character Vault views without altering background sheet selection.

## Impact

- Code: `crates/atelier-app/src/main.rs` only (UI state, target resolution, preview action bars, targeted apply helpers, and headless UI tests).
- No database schema, network protocol, external compendium pack format, or dependency changes.

## Out of Scope

- Editing offline lobby drafts directly from the Compendium Browser.
- Multi-target batch apply (for example, "Add to All").
- Changing `selected_actor_id` or `local_vault_selected_id` behind the modal when changing the browser dropdown.
- Changes to external pack schemas or `atelier-core` / `atelier-net` APIs.
