# Change: Drop-Down Menus for Character Dice Roll Options (#34)

## Why

The Characters drawer's **Checks & Rolls** section previously laid out roll modes as loose wrapped selectable items and roll actions as stacked collapsible headers full of buttons, creating unnecessary vertical bloat and visual clutter. Similarly, the GM **Opposition Queue** card threw all pack challenge buttons, GM fields, and custom roll/target inputs together at once regardless of the selected challenge type.

## What Changes

- Store the currently selected non-GM character action (`actor_roll_action_id`) on `AtelierApp`, defaulting on pack load and falling back safely via `resolve_actor_roll_action`.
- Render **Checks & Rolls** directly beneath the character name/owner card (above the system pack sheet sections) with `roll_modes` (when multiple modes exist) as a compact `Mode` `egui::ComboBox`.
- Replace stacked `CollapsingHeader` action button lists with a grouped `Check` `egui::ComboBox` (labeled with group headings/separators when multiple groups exist) paired with a single **Roll** trigger button.
- Store the selected GM opposition action (`opposition_action_id`) on `AtelierApp` via `resolve_opposition_action`, replace wrapped GM opposition action buttons and separate custom rows with a single `Challenge` `egui::ComboBox` (combining pack `gm_only` actions and `Custom Roll` / `Custom Target`) paired with one **Roll** button, and filter both visible GM fields (`gm_field_relevant_for_action`) and `raise_gm_opposition` sheet evaluation to only options relevant to the selected challenge.
- Add headless UI tests `checks_and_rolls_dropdown_selects_mode_and_action_and_triggers_roll` and `gm_opposition_dropdown_filters_relevant_fields_and_triggers_challenges`.

## Impact

- `crates/atelier-app/src/main.rs`
- `openspec/specs/desktop-shell/spec.md`
