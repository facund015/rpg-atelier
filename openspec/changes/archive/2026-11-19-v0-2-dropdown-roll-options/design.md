## Context

Issue #34 requests replacing the wrapped roll-mode list and stacked collapsible action button groups in **Checks & Rolls** with compact drop-down menus (`egui::ComboBox`) paired with a single **Roll** button, and applying the same drop-down cleanup plus context-sensitive field hiding to the GM **Opposition Queue** card.

## Decisions

- **State & Fallback**: Track `actor_roll_action_id: String` and `opposition_action_id: String` on `AtelierApp`, initialized in `load_pack_for_snapshot` and resolved at render time via `resolve_actor_roll_action` and `resolve_opposition_action` so campaign/pack switches always select valid actions without manual user reset.
- **Top-of-Sheet Placement**: Render **Checks & Rolls** directly below the character name/owner card inside `characters_sheet_scroll` (above system pack trait and skill sections) so dice roll controls sit at the top of the sheet without pinning extra fixed height above the scroll area.
- **Single-Row Action Trigger Layout**: Place `Check` / `Challenge` label, the remaining-width `ComboBox`, and the `Roll` primary button inside a right-to-left inner layout so the `Roll` button never clips inside the 310px side drawer.
- **GM Challenge Relevance Filtering**: Use `gm_field_relevant_for_action` both when rendering GM `gm_only` fields (plus conditional `Dice` / `Target Value` rows for `custom_dice` / `custom_target`) and when retaining keys in `raise_gm_opposition`, preventing hidden fields (such as `opp_extra_dice` during `roll_challenge_pool`) from silently affecting evaluated rolls.
