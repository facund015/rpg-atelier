# Spec Delta

## ADDED Requirements

### Requirement: Render Offline Sheet drafts with the unified Character Vault sheet interface
The Launcher `Offline Sheet` editor SHALL render cached campaign characters with the same unified header, two-column responsive layout, checks and rolls, actions, spellcasting, rests, defenses, inventory, passive bonuses, and currency controls as the Character Vault, while keeping `Back`, `Character`, draft status, and `Discard Draft`. Opening the Compendium Browser during offline editing SHALL target compatible offline draft characters.

#### Scenario: Editing, rolling, resting, and discarding in the unified Offline Sheet UI
- **WHEN** a disconnected player opens `Offline Sheet` on a Saved Lobby, edits sheet fields, spends a spell slot or use, executes an action, triggers a check roll, takes a rest, or clicks `Discard Draft`
- **THEN** the editor displays the unified header (without duplicate raw identity or spellcasting pack sections on D&D 5e), uses a two-column layout on wide viewports, persists edits and action/rest mutations as a dirty offline draft with live status feedback, and `Discard Draft` reverts the draft to base state and refreshes cached derived values immediately

#### Scenario: Applying a Compendium Browser entry to an open Offline Sheet draft
- **WHEN** a player opens `Browser` from the Launcher top bar while editing an Offline Sheet and clicks `Add to <Name>` on a compatible entry
- **THEN** the target selector lists compatible owned offline characters from that lobby defaulting to the active character, applies the entry directly to that offline draft, marks it dirty, and refreshes the rendered sheet immediately
