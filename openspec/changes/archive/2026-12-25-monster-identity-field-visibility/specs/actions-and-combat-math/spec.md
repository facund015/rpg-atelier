# Spec Delta

## ADDED Requirements

### Requirement: Hide empty player-only identity fields on D&D 5e monster cards
On `"dnd5e"` monster sheets (`actor_kind == "monster"`) in both campaign and Character Vault views, the top identity header SHALL omit `Class` (`class_name`), `Background` (`background`), and 2024 `Origin` (`origin_feat`) whenever their values are missing or blank, render them whenever populated, and keep all identity fields visible on non-monster characters.

#### Scenario: Monster card with empty player-only fields hides them and balances layout
- **WHEN** a `"2014"` or `"2024"` monster actor such as `Marsh Drake` opens in Campaign Characters or Character Vault with missing or whitespace-only `class_name`, `background`, and `origin_feat`
- **THEN** the identity header omits `Class`, `Background`, and `Origin` while rendering the remaining fields cleanly without an empty half-width column

#### Scenario: Populated monster fields and non-monster character sheets stay visible
- **WHEN** a monster actor such as `Iron Construct` has a non-empty `class_name` or `background`, or a player character such as `Kestrel` renders with blank identity fields
- **THEN** `Iron Construct` shows its populated field(s), and `Kestrel` continues displaying all four editable identity fields
