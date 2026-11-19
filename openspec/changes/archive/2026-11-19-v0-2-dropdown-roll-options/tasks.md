## 1. Compact Drop-Down Controls

- [x] 1.1 Add `actor_roll_action_id` state and `resolve_actor_roll_action` helper in `crates/atelier-app/src/main.rs`.
- [x] 1.2 Replace wrapped `roll_modes` toggles and stacked `CollapsingHeader` action button lists with `Mode` and grouped `Check` `egui::ComboBox` controls plus a **Roll** button.

## 2. Verification & Sync

- [x] 2.1 Add `checks_and_rolls_dropdown_selects_mode_and_action_and_triggers_roll` test.
- [x] 2.2 Sync delta spec to `openspec/specs/desktop-shell/spec.md` and pass tests, clippy, and strict OpenSpec validation.
