# Proposal

## Why

The `Selected Token` and `Selected Tokens` inspector cards currently live inside `render_play_tab_right_cards` in the Play tab sidepanel (`crates/atelier-app/src/main.rs`). Editing or inspecting selected canvas tokens forces the GM or Co-GM to open and scroll the right drawer instead of acting directly on the canvas. Moving these controls into a compact floating canvas HUD overlay modeled on `render_selected_map_menu` (`hud_selected_map_menu`) keeps token controls immediately accessible even when the right drawer is closed or set to the `Characters` tab.

## What Changes

- Add a floating canvas HUD overlay (`hud_selected_token_menu`, rendered by `render_selected_token_menu`) that reuses `hud_selected_map_menu`'s exact canvas position and layout via a shared `selected_canvas_menu_layout` helper (`left_x` below the top HUD bars side-by-side with `hud_dice_log_bar`, falling back below `hud_dice_log_bar` on narrow viewports, clamped above `hud_bottom_tools` with vertical scrolling), because a placed map and a token cannot be selected at the same time.
- Preserve all single-token controls inside the overlay: compact header with truncated token label and `Done` dismiss button, actor-synced `Label` (disabled when linked to an actor), gridless `World` vs. gridded `Zone` `Size` drag value, duplicate-safe `Actor` link selector, linked actor HP / Temp HP quick controls with `Open Sheet` (which also opens the right drawer on the `Characters` tab), color swatches, `Set Image` / `Clear`, `Visibility` toggle with initiative hidden sync, and `Delete Token` confirmation.
- Preserve multi-token controls inside the overlay: header `Selected Tokens (<N>)` with `Done` dismiss button, visible/hidden count summary, and `Show to Players` / `Hide from Players` actions only.
- Gate the overlay on `self.has_gm_access()` so both Host GMs and promoted Co-GMs see it while regular remote players do not (and live Co-GM revocation hides it cleanly).
- Remove the duplicate `Selected Token` and `Selected Tokens` cards from `render_play_tab_right_cards` in the Play tab sidepanel while keeping GM Opposition and Draft Conflicts cards intact.
- Keep map placement selection and token selection mutually exclusive by clearing token selection in `add_map_to_active_scene` and `Scenes` popup placement selection, and defensively suppressing `hud_selected_token_menu` whenever `selected_placement_id` is set.

## Capabilities

### New Capabilities

(None)

### Modified Capabilities

- `desktop-shell`: Add a requirement for rendering the compact selected-token canvas overlay in the shared selected-map overlay slot (single-token and multi-token controls, responsive non-overlapping placement, `Done`/`Open Sheet` behavior, and GM/Co-GM gating) and removing the duplicate Play tab sidepanel cards.
- `monsters-and-token-hp`: Update the token images, visibility, and multi-token area selection requirement so the visibility-only multi-token inspector lives in the floating selected-token canvas overlay instead of the sidepanel inspector.

## Impact

- `crates/atelier-app/src/main.rs`: Extract `selected_canvas_menu_layout`, add `render_selected_token_menu` wired from `render_hud_overlays`, clear token selection when selecting a placed map from library/Scenes actions, remove the legacy selected-token cards from `render_play_tab_right_cards`, and update/add HUD overlay and token inspector unit tests.
- Zero changes to SQLite schema, `atelier-core`, `atelier-net` wire protocol, or external dependencies.
