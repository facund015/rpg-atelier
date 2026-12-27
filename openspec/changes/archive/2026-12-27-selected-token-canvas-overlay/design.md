# Design

## Context

See `proposal.md` for motivation. Currently, `render_play_tab_right_cards` in `crates/atelier-app/src/main.rs` owns both the `Selected Token` and `Selected Tokens` cards, so inspecting or adjusting a selected token requires opening and scrolling the right drawer on the `Play` tab. The existing `render_selected_map_menu` (`hud_selected_map_menu`) establishes the compact floating canvas HUD overlay pattern with `theme::hud_pill_frame()`, tight spacing, truncated header label, `Done` dismiss action, and vertical scroll clamping above `hud_bottom_tools`.

Canvas selection state in `crates/atelier-app/src/canvas.rs` already keeps map and token selection mutually exclusive during canvas pointer interactions (`handle_select_input` and double-click selection). Because a placed map and a token cannot be selected at the same time, both floating menus can share the exact same screen slot via a common layout helper. However, selecting a placed map from `add_map_to_active_scene` or `render_scenes_popup` currently sets `self.canvas.selected_placement_id = Some(pid)` without calling `self.canvas.clear_token_selection()`.

## Goals / Non-Goals

**Goals:**
- Move single-token and multi-token inspector controls into a compact floating `hud_selected_token_menu` overlay reusing `hud_selected_map_menu`'s exact position, sizing, and visual density.
- Keep both overlays clear of `hud_top_left`, `hud_top_right`, `hud_dice_log_bar`, and `hud_bottom_tools` across viewport widths `900..=1360` with both collapsed and expanded dice & session log states.
- Preserve every existing single-token and multi-token action for both Host GMs and promoted Co-GMs, including `Done` dismissal and `Open Sheet` opening the right drawer directly to `Characters`.
- Eliminate duplicate selected-token cards from `render_play_tab_right_cards`.

**Non-Goals:**
- Changing `TokenRecord` storage, SQLite schema, `atelier-net` wire protocol, or canvas hit-testing/dragging logic.
- Redesigning `hud_selected_map_menu`'s position or controls.
- Exposing token editing controls to non-GM remote players.

## Decisions

1. **Mirror `render_selected_map_menu` styling and compact density**
   - Use `theme::hud_pill_frame().inner_margin(egui::Margin::symmetric(9, 7))`, `item_spacing = vec2(5.0, 4.0)`, `interact_size = vec2(38.0, 22.0)`, `button_padding = vec2(6.0, 2.0)`, `egui::Order::Foreground`, and `ScrollArea::vertical().id_salt("hud_selected_token_menu_scroll")`.
   - Share width and margin calculations (`250.0` nominal, clamped `220.0..=250.0` on narrow viewports, yielding ~`232 px` inner width so `render_quick_hp_controls` fits cleanly).

2. **Reuse `hud_selected_map_menu` position via `selected_canvas_menu_layout` and `show_selected_canvas_menu_area`**
   - Extract `AtelierApp::selected_canvas_menu_layout(canvas_rect, left_x, top_hud_bottom, dice_rect, bottom_tools_rect, frame) -> (egui::Pos2, f32, f32, f32)` and shared chrome helper `AtelierApp::show_selected_canvas_menu_area`.
   - Place at `(left_x, top_hud_bottom + 8.0)` when `dice_rect.left() - left_x - 8.0 >= 240.0` (width capped at `250.0`), otherwise fall back to `(left_x, dice_rect.bottom() + 8.0)` with width clamped `220.0..=250.0`.
   - Clamp `max_scroll_h = (bottom_tools_rect.top() - pos.y - 8.0 - frame_margin.y).max(24.0)` to stay strictly above `hud_bottom_tools`.
   - Cache `(measured_h, was_scrolling)` per menu in `egui` temp data with `4 px` hysteresis: render directly in `ui.vertical` when content fits in `max_scroll_h` (avoiding spurious scrollbars and wasted gutter), and switch to `ScrollArea::vertical` with a non-overlapping `ScrollStyle::solid()` scrollbar (`bar_width = 6.0`, `bar_inner_margin = 4.0`, `bar_outer_margin = 2.0`) only when content overflows `max_scroll_h`.
   - Alternative considered: maintaining a separate top-right anchor below `hud_dice_log_bar` or always wrapping in `ScrollArea`. Rejected because map and token selection are mutually exclusive and unconditional `ScrollArea` triggered spurious scrollbars and reserved gutter space on normal desktop heights.

3. **Strict mutual exclusion between map placement and token overlays**
   - Update `add_map_to_active_scene` and `render_scenes_popup` to call `self.canvas.clear_token_selection()` whenever they set `self.canvas.selected_placement_id = Some(pid)`.
   - Return early in `render_selected_token_menu` when `self.canvas.selected_placement_id.is_some()` so the two overlays can never paint over each other even if both IDs are set programmatically.

4. **Header order and `Open Sheet` drawer behavior**
   - Single-token header: `Done` button, truncated token label in `theme::ACCENT_BRASS` with full-label hover tooltip (matching `render_selected_map_menu` long-name truncation safety).
   - Multi-token header: `Done` button and `Selected Tokens (<N>)`.
   - Clicking `Open Sheet` sets `self.drawer_open = true` in addition to resetting filters, selecting the actor, and switching to `DrawerTab::Characters`, because the overlay can now be used while the drawer is closed.

5. **Role gating and Co-GM revocation**
   - Gate `render_selected_token_menu` on `self.has_gm_access()` (identical to `render_selected_map_menu` and the previous Play tab cards). Existing Co-GM handlers (`GmActionRequest::UpdateToken`, `set_tokens_visibility`, `adjust_actor_hp`, `update_actor_temp_hp`, `PendingDeleteAction::CampaignToken`) and Host SQLite + initiative sync remain unchanged.

6. **Verification strategy**
   - Update `token_image_visibility_and_multi_select_inspector_only_toggles_visibility` to assert single-token and multi-token controls render inside `hud_selected_token_menu` (not the Play tab drawer).
   - Verify `Done` dismissal, `Open Sheet` opening a closed drawer to `Characters`, Host/Co-GM visibility vs. regular remote player hiding, long token label truncation, a resize sweep (`900..=1360`, collapsed and expanded dice log) asserting non-overlap against `hud_top_left`, `hud_top_right`, `hud_dice_log_bar`, and `hud_bottom_tools`, exact coordinate parity with `hud_selected_map_menu`, and defensive suppression when `selected_placement_id` is set.

## Risks / Trade-offs

- **Expanded dice log on narrow canvas (`900 px` total width, `560 px` canvas width)**: When `side_by_side_budget < 240.0`, the shared layout stacks below `dice_rect`. → Mitigation: Clamp `max_scroll_h` above `hud_bottom_tools` and verify across `900..=1360` with both collapsed and expanded dice log states.
- **Single-token edit code moving out of `render_play_tab_right_cards`**: Subtle regression risk in initiative visibility sync or duplicate-actor linking checks. → Mitigation: Move the exact existing logic intact without refactoring unrelated token mutations, and cover both flows in tests.
