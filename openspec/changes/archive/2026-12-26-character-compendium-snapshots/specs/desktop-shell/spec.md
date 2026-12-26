# Spec Delta

## ADDED Requirements

### Requirement: Display and label character-derived snapshots in the Compendium Browser
The desktop shell SHALL label `campaign-characters` snapshots clearly as `Character-derived` in the Compendium Browser list and preview header, include `"character-derived"` in search matching, support the `actions` category for filtering, previewing, and applying to characters, hide manual `Remove` on derived entries with an auto-sync note, and auto-reconcile snapshots on campaign open and every GM-side PC mutation.

#### Scenario: Browsing, filtering, searching, and applying a character-derived snapshot
- **WHEN** a user opens the Compendium Browser on Campaign Snapshots, searches `"character-derived"` or filters by `Actions` or `Spells`, inspects `Iron Slash`, and clicks `Add to Character` on another editable PC
- **THEN** derived rows display a `Character-derived` label separately from external pack snapshots, the preview displays `Character-derived` source metadata with no manual `Remove` button and an auto-sync note, and `Add to Character` applies the entry cleanly

#### Scenario: Automatically updating campaign snapshots after PC changes in the desktop shell
- **WHEN** the GM opens an existing campaign or imports, creates, edits, syncs from D&D Beyond, resolves a draft conflict for, or deletes a PC
- **THEN** the campaign's `Character-derived` snapshots reflect the updated PC set immediately without manual refresh while preserving external and manually added snapshots
