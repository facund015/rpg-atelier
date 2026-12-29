# Design

## Context

See `proposal.md` for motivation. In `crates/atelier-app/src/main.rs`, `render_gm_launcher` currently displays `render_gm_workspace_card` alongside `render_saved_campaigns_card` even when saved campaigns exist, and `render_player_launcher` currently displays `render_join_p2p_card` above the `Saved Lobbies` card even when saved lobbies exist. By contrast, `render_characters_tab` (from `compact-characters-sidebar-toolbar`) already uses a compact header `+` trigger when items exist and falls back to inline creation controls when empty.

## Goals / Non-Goals

**Goals:**
- Replicate the header `+` trigger and empty-list inline fallback across both `Saved Campaigns` and `Saved Lobbies`.
- Keep GM `System` and `System Modules` `ComboBox` widgets fully functional inside the `New Campaign` dialog without premature outside-click dismissal.
- Keep in-flight lobby connection cancellation reachable even when the `Join Lobby` dialog is closed.
- Preserve existing empty-state onboarding layouts, the 2-column `Saved Lobbies` grid at `>= 920 px`, and narrow (`420x700`) / wide (`1920x1080`) Launcher usability.

**Non-Goals:**
- Changing `openspec/changes/general-settings/`, the Characters sidebar toolbar, or Character Vault / Offline Sheet layouts.
- Changing SQLite storage, saved campaign/lobby JSON formats, or P2P wire protocol behavior.

## Decisions

1. **Centered `egui::Modal` (`Order::Foreground`) instead of `egui::Popup::menu`**
   - `render_gm_workspace_card` embeds `egui::ComboBox` widgets for `System` and single-select setup groups in `render_pack_setup_ui`. Inside an `egui::Popup::menu(..., CloseOnClickOutside)`, clicking a nested `ComboBox` popup frequently dismisses the parent popup.
   - Using a centered `egui::Modal` at default `Order::Foreground` (and omitting per-frame `ctx.move_to_top(modal_area.layer())`) allows nested `ComboBox` popups to stack above the modal without triggering `modal_resp.should_close()`, dims and blocks background Launcher cards consistently with `General Settings`, prevents narrow-viewport clipping via clamped width and a vertical `ScrollArea`, and uses explicit `LEFT_TOP` `fixed_pos` with `.fade_in(false)` to avoid Frame-1 sizing-pass invisibility.
   - Both `New Campaign` and `Join P2P Session` use this identical `egui::Modal` pattern for visual consistency across roles.
   - Alternative considered: anchored `egui::Popup::menu` directly below `+` — rejected because of nested `ComboBox` dismissal bugs in the GM campaign form and narrow-screen clipping on `420x700`.

2. **Shared form body helpers (`render_gm_workspace_form_contents`, `render_join_p2p_form_contents`)**
   - Extract the inner form controls from `render_gm_workspace_card` and `render_join_p2p_card` so the exact same widget code renders inline (when empty) and inside the modal (when saved items exist).
   - Add `Enter`-to-submit support on campaign name, custom path, and Lobby ID text edits.
   - Auto-close `launcher_campaign_modal_open` only when `create_campaign()` succeeds or `open_campaign()` starts loading (`self.snapshot.is_some() || self.is_loading_campaign()`); auto-close `launcher_join_modal_open` only when `join_lobby()` starts connecting (`self.is_joining_lobby()`). If validation fails (such as missing/invalid path or invalid Lobby ID), keep the modal open and display `self.status_message` inside the modal as inline feedback.

3. **Full-width vertical layout when saved items exist; preserve inline 2-column onboarding when empty**
   - GM Launcher with `saved_campaigns` non-empty: render optional `Opening campaign... [Cancel]` banner, full-width `GM Character Vault` summary card, then full-width `Saved Campaigns` card with right-aligned `+ New Campaign` (or icon-only `+` below `480.0 px` with tooltip) and a 2-column subcard grid when `available_width() >= 960.0 && campaigns.len() >= 2`.
   - Player Launcher with `saved_lobbies` non-empty: render `Active Profile` bar, optional `Joining lobby... [Cancel]` banner, full-width `Local Characters` summary card, then full-width `Saved Lobbies` card with right-aligned `+ Join Lobby` (or icon-only `+` below `480.0 px` with tooltip), keeping the existing 2-column grid (`available_width() >= 920.0 && lobbies.len() >= 2`) expected by `saved_lobby_remove_works_in_two_column_grid_and_tests_never_touch_default_path`.
   - Empty saved lists (`0` campaigns or `0` lobbies): keep the existing 2-column inline onboarding layouts (`Campaign Workspace` + `GM Character Vault`; `Local Characters` + `Join P2P Session`) so first-time users see creation/join controls immediately and existing empty-state tests remain intact.

4. **Modal lifecycle, layering, and hover-popup hygiene**
   - Add `launcher_campaign_modal_open: bool` and `launcher_join_modal_open: bool` (default `false`) to `AtelierApp`.
   - Clear both flags on `select_launcher_role`, `clear_launcher_role`, `close_campaign`, opening `local_vault_view_open` or `offline_draft_lobby_id`, opening `settings_modal_open` or `profile_modal_open`, and whenever the corresponding saved list becomes empty (for example, after confirming removal of the last saved entry).
   - Guard `saved_lobby_id_popup` so it hides whenever `launcher_join_modal_open || settings_modal_open || profile_modal_open || pending_delete.is_some()`.
   - Render `render_launcher_campaign_modal` and `render_launcher_join_modal` on the Launcher branch of `render_ui` after `render_launcher` and before `render_delete_confirm_modal` and `render_settings_modal` (`Order::Tooltip`) so delete confirmations and settings always layer cleanly above them.

## Risks / Trade-offs

- [Modal hides `self.status_message` behind dimmed backdrop on validation error] → Mitigation: render a concise muted/danger inline status line inside each modal whenever validation fails, and close the modal only on valid submission.
- [Stacked modal z-order if user opens Settings while campaign/join modal is open] → Mitigation: clear `launcher_campaign_modal_open` and `launcher_join_modal_open` whenever opening Settings or Profile modals, and keep `Order::Tooltip` on delete-confirm and Settings modals.
- [Disabled `+ Join Lobby` button while connecting could surprise users] → Mitigation: disable `+ Join Lobby` and saved-lobby `Join` buttons with hover tooltip while `is_joining_lobby()` is true, and show the prominent inline `Joining lobby... [Cancel]` banner at the top of the Player Launcher.
