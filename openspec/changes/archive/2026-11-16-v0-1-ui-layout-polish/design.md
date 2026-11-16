# Design

## Context

GitHub issues #11 and #12 document HUD bar overlap under constrained viewport widths and uneven box/input/roll-card widths in `crates/atelier-app/src/main.rs`, `theme.rs`, and `canvas.rs` (confirmed visually in the campaign sidebar where `Scene & Tokens`, `Dice & Session Log`, and individual roll log cards shrink to text width).

## Goals / Non-Goals

**Goals:**
- Guarantee top-left and top-right HUD pills never intersect or clip outside `canvas_rect` at any viewport width or drawer state.
- Ensure every card inside `session_panel` and its `ScrollArea` spans the exact uniform available width, eliminating ragged edges on `Scene & Tokens`, `Dice & Session Log`, and variable-length roll log cards.
- Centralize layout constants (`RADIUS_*`, `MARGIN_*`, `SWATCH_SIZE`) and shared helpers (`show_full_width_card`, `show_full_width_subcard`, `color_swatch_button`) in `theme.rs`.

**Non-Goals:**
- Changing viewport breakpoints for tools or altering user workflow/navigation introduced in `v0-1-role-launcher`.

## Decisions

1. **Same-frame measured HUD collision avoidance (`render_hud_overlays`)**
   - *Choice*: Render `hud_top_right` first anchored at `RIGHT_TOP` within `(canvas_width - 28.0)`. Read exact `right_rect = right_area.response.rect`. Compute `remaining_left = right_rect.left() - (canvas_rect.min.x + 14.0) - 10.0`. If `remaining_left >= 220.0`, place `hud_top_left` on row 1 (`top_left_pos`) clamped to `remaining_left` with truncating labels; otherwise wrap `hud_top_left` cleanly onto row 2 (`right_rect.bottom() + 8.0`) using full `canvas_width - 28.0`.
   - *Rationale*: Exact same-frame rect geometry avoids guessing widths with hardcoded constants and avoids multi-frame flicker.

2. **Full-width frame helper & solid scrollbar lane (`theme.rs`)**
   - *Choice*: Add `show_full_width_subcard` / `show_full_width_card` in `theme.rs` which set `ui.set_width((ui.available_width() - frame.inner_margin.sum().x).max(40.0))` before rendering child widgets, and configure solid scrollbar margins (`style.spacing.scroll = ScrollStyle::solid()`) so vertical scrollbars never overlap roll card borders.
   - *Rationale*: Forces `egui::Frame` containers to expand cleanly to full container width regardless of short or long inner content, making roll cards wrap cleanly inside fixed bounds instead of shrinking/growing with roll text.

3. **Right-to-left anchored action rows for input + button forms**
   - *Choice*: For `[TextEdit | Button]` rows (`map_path_input`, `new_token_label`, `dice_input`, `campaign_path_input`), allocate the action button first inside `Layout::right_to_left(Align::Center)` and fill remaining left space with `TextEdit::desired_width(ui.available_width())`, and put `[Label | TextEdit]` rows in aligned two-column `egui::Grid`s or remaining-width rows.
   - *Rationale*: Removes ad-hoc widths (`120.0`, `130.0`, `150.0`, `160.0`, `240.0`) and aligns every input/button edge cleanly.

## Risks / Trade-offs

- **Wrapping `hud_top_left` onto row 2 on very narrow screens** → Uses slightly more top vertical space (~36 px) only when width is too narrow for one row, preventing text clipping or pill overlap.
