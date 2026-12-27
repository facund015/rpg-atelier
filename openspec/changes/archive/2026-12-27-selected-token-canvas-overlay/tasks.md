# Tasks

## 1. Selection Coupling and Shared Overlay Layout Helper

- [x] 1.1 Extract `selected_canvas_menu_layout` in `crates/atelier-app/src/main.rs` shared by `render_selected_map_menu` and `render_selected_token_menu`, and update `add_map_to_active_scene` and the `Scenes` popup placement select action to call `self.canvas.clear_token_selection()` when setting `selected_placement_id`. Verify with `cargo check -p atelier-app`.

## 2. Shared-Slot Selected-Token Canvas Overlay

- [x] 2.1 Implement `render_selected_token_menu` in `crates/atelier-app/src/main.rs` gated on `self.has_gm_access() && self.canvas.selected_placement_id.is_none()`, modeled on `render_selected_map_menu` (`theme::hud_pill_frame()`, compact margins/spacing, vertical `ScrollArea`, `egui::Order::Foreground`) and reusing `selected_canvas_menu_layout`. Preserve all single-token controls (header with `Done` and truncated token label, actor-synced `Label`, `World`/`Zone` `Size`, duplicate-safe `Actor` link selector, linked actor HP / Temp HP quick controls + `Open Sheet` setting `self.drawer_open = true` and `DrawerTab::Characters`, color swatches, `Set Image`/`Clear`, `Visibility` toggle with initiative hidden sync, and `Delete Token` confirmation) and multi-token controls (header `Selected Tokens (<N>)` with `Done`, visibility summary, and `Show to Players`/`Hide from Players` only). Wire `render_selected_token_menu` in `render_hud_overlays` and verify it compiles cleanly.
- [x] 2.2 Remove the legacy `Selected Token` and `Selected Tokens` cards from `render_play_tab_right_cards` in `crates/atelier-app/src/main.rs` while keeping `render_gm_opposition_card` and `render_draft_conflicts_card` intact. Verify no duplicate selected-token cards remain in the Play tab via unit test assertions in Group 3.

## 3. Tests and Final Verification

- [x] 3.1 Update `token_image_visibility_and_multi_select_inspector_only_toggles_visibility` in `crates/atelier-app/src/main.rs` to assert single-token and multi-token controls render inside `hud_selected_token_menu` (and not inside the Play tab drawer), verify `Hide from Players`/`Show to Players`, and verify `Done` clears token selection.
- [x] 3.2 Add unit test coverage in `crates/atelier-app/src/main.rs` verifying `Open Sheet` opens a closed drawer directly to `Characters`, Host GM and promoted Co-GM see `hud_selected_token_menu` while regular remote players do not, long token labels truncate before `Done`, a resize sweep (`900..=1360`, collapsed and expanded dice log) confirms `hud_selected_token_menu` never intersects `hud_top_left`, `hud_top_right`, `hud_dice_log_bar`, or `hud_bottom_tools`, and `hud_selected_token_menu` matches `hud_selected_map_menu`'s exact position/width and suppresses itself when a map placement is selected.
- [x] 3.3 Run `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, and `openspec validate "selected-token-canvas-overlay"` and confirm zero failures and zero warnings.

## Workflow follow-up

- Review and sync delta specs, archive `selected-token-canvas-overlay`, and open a PR onto `main` closing Issue #112 once implementation and verification pass.
