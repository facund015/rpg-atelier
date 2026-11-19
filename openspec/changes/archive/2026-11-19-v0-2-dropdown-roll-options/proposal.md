# Change: Drop-Down Menus for Character Dice Roll Options (#34)

## Why

The Characters drawer's **Checks & Rolls** section previously laid out roll modes as loose wrapped selectable items and roll actions as stacked collapsible headers full of buttons, creating unnecessary vertical bloat and visual clutter.

## What Changes

- Store the currently selected non-GM character action (`actor_roll_action_id`) on `AtelierApp`, defaulting on pack load and falling back safely via `resolve_actor_roll_action`.
- Render `roll_modes` (when multiple modes exist) as a compact `Mode` `egui::ComboBox` inside **Checks & Rolls**.
- Replace stacked `CollapsingHeader` action button lists with a grouped `Check` `egui::ComboBox` (labeled with group headings/separators when multiple groups exist) paired with a single **Roll** trigger button.
- Add headless UI test `checks_and_rolls_dropdown_selects_mode_and_action_and_triggers_roll`.

## Impact

- `crates/atelier-app/src/main.rs`
- `openspec/specs/desktop-shell/spec.md`
