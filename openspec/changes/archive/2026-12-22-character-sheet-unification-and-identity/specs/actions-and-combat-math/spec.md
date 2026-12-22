# Spec Delta

## ADDED Requirements

### Requirement: Embed editable D&D 5e Character Identity and multiline Notes in the top actor header
On `"dnd5e"` sheets in `"live"` and `"vault"` views, the shared top actor header card SHALL embed editable `"2014"` (`class_name`, `race`, `background`, `alignment`, `inspiration`) or `"2024"` (`class_name`, `species`, `background`, `origin_feat`, `heroic_inspiration`, weapon masteries) fields plus a full-width collapsible multiline `Notes` editor (`feats_notes` or `general_feats`). Both views SHALL omit the redundant bottom `"identity"` pack section while keeping `"offline"` drafts compatible.

#### Scenario: Editing 2014 and 2024 identity fields and multiline notes inside the top header card
- **WHEN** a `"dnd5e"` `"2014"` or `"2024"` character opens in the Campaign Characters tab or Character Vault and the user edits `Class`, `Race`/`Species`, `Background`, `Alignment`/`Origin`, `Inspiration`/`Heroic Insp`, or multiline `Notes`
- **THEN** the updated values persist to the matching underlying sheet keys (`class_name`, `race`/`species`, `background`, `alignment`/`origin_feat`, `inspiration`/`heroic_inspiration`, `weapon_mastery_primary`, `weapon_masteries`, `feats_notes`/`general_feats`), `Notes` expands automatically when non-empty, and no duplicate bottom `Character Identity` card renders
