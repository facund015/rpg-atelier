## 1. Compact Drop-Down Controls

- [x] 1.1 Add `actor_roll_action_id` state and `resolve_actor_roll_action` helper in `crates/atelier-app/src/main.rs`.
- [x] 1.2 Replace wrapped `roll_modes` toggles and stacked `CollapsingHeader` action button lists with `Mode` and grouped `Check` `egui::ComboBox` controls plus a **Roll** button.
- [x] 1.3 Add `opposition_action_id`, `resolve_opposition_action`, and `gm_field_relevant_for_action`, replace GM opposition buttons/custom rows with a `Challenge` `ComboBox` + **Roll** button, and hide/filter irrelevant GM fields per selected challenge.

## 2. Verification & Sync

- [x] 2.1 Add `checks_and_rolls_dropdown_selects_mode_and_action_and_triggers_roll` and `gm_opposition_dropdown_filters_relevant_fields_and_triggers_challenges` tests.
- [x] 2.2 Sync delta spec to `openspec/specs/desktop-shell/spec.md` and pass tests, clippy, and strict OpenSpec validation.
