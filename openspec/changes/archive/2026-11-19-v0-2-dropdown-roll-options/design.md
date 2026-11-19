## Context

Issue #34 requests replacing the wrapped roll-mode list and stacked collapsible action button groups in **Checks & Rolls** with compact drop-down menus (`egui::ComboBox`) paired with a single **Roll** button.

## Decisions

- **State & Fallback**: Track `actor_roll_action_id: String` on `AtelierApp`, initialized in `load_pack_for_snapshot` to the first non-GM action and resolved at render time via `resolve_actor_roll_action` so campaign/pack switches always select a valid check without manual user reset.
- **Single-Row Action Trigger Layout**: Place `Check` label, the remaining-width `ComboBox`, and the `Roll` primary button inside a right-to-left inner layout so the `Roll` button never clips inside the 310px side drawer.
