## ADDED Requirements

### Requirement: Track spell slots, pact magic slots, and derived slot summaries in the D&D system pack
The built-in `"dnd5e"` system pack SHALL declare integer fields for spell slots (`spell_slot_1_used`/`max` through `spell_slot_9_used`/`max`), Pact Magic slots (`pact_slot_level`, `pact_slot_used`, `pact_slot_max`), and a derived `spell_slots_summary` string reporting used counts, while keeping legacy `"dnd5e"` sheets and campaigns valid via automatic pack refresh.

#### Scenario: Evaluating non-zero spell and pact slot summaries on a caster sheet
- **WHEN** a `"dnd5e"` sheet sets `spell_slot_1_max = 4`, `spell_slot_1_used = 1`, `pact_slot_level = 2`, `pact_slot_max = 2`, and `pact_slot_used = 1`
- **THEN** the pack script computes `spell_slots_summary` listing remaining or used counts for level 1 and Pact Magic without including unused zero-max levels

#### Scenario: Refreshing existing campaigns and vault characters with new slot fields
- **WHEN** an existing `"dnd5e"` campaign database or local vault character saved before slot fields existed is reopened
- **THEN** the built-in pack refresh updates the stored manifest and sheet columns cleanly while preserving all existing actor field values
