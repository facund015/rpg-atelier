# Proposal

## Why

GitHub issue #96 notes that `render_dnd5e_identity_and_notes` (`crates/atelier-app/src/main.rs`) unconditionally renders player-oriented identity inputs (`Class`, `Background`, and 2024 `Origin`) on monster cards (`actor_kind == "monster"`). Most monsters lack those attributes, which adds empty clutter to monster headers in both Campaign Characters and Character Vault views.

## What Changes

- **Conditionally hide empty player-only identity fields on monsters**: On `"dnd5e"` monster cards (`actor_kind == "monster"`), omit `Class` (`class_name`), `Background` (`background`), and 2024 `Origin` (`origin_feat`) whenever their values are missing or blank, while still showing any field that has a non-empty value.
- **Dynamic identity column layout**: Adapt the identity row between a single full-width column (when `<= 1` field is visible or the card is narrow) and a balanced two-column split (`div_ceil(2)`) so no empty half-width gap appears.
- **Unchanged PC and NPC sheets**: Keep all four identity fields always visible and editable on player characters and non-monster NPCs.

### Out of Scope

- Changing `build_creature_sheet_from_compendium`.
- Removing `Notes`, `Inspiration`, or `Heroic Insp` controls.
- Altering non-`"dnd5e"` system packs.

## Capabilities

### New Capabilities

### Modified Capabilities

- `actions-and-combat-math`: Hide empty `Class`, `Background`, and 2024 `Origin` identity fields on `"dnd5e"` monster cards in both Campaign and Character Vault views while displaying them when populated and preserving non-monster character identity layouts.

## Impact

- `crates/atelier-app/src/main.rs` — Filter logic and responsive column split in `render_dnd5e_identity_and_notes`, plus headless UI tests.
- Zero schema migrations and zero changes to `atelier-core` or `atelier-net`.
