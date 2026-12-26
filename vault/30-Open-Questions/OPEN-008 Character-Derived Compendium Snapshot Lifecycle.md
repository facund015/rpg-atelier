---
id: OPEN-008
type: open-question
status: open
order: 8
tags:
  - open-question
  - compendium
  - characters
  - sync
  - privacy
related:
  - "[[_Open-Questions-MOC]]"
  - "[[DEC-016 Character-Derived Campaign Compendium Snapshots]]"
  - "[[DEC-013 External Compendium Packs and Offline Character Import]]"
  - "[[DEC-009 State Authority and Offline Drafts]]"
---

# OPEN-008: Character-Derived Compendium Snapshot Lifecycle

## Question
How should [[DEC-016 Character-Derived Campaign Compendium Snapshots]] identify, merge, update, clean up, and scope visibility for entries extracted from player characters into `compendium_snapshots`?

## Open Design Points
- **Deduplication key and precedence**: Define stable keys to avoid duplicate snapshots when multiple characters share the same entry or when an entry already exists from an external `rpg-atelier-source` pack (and which source wins on collision).
- **Published element categories**: Decide which character elements map into `CompendiumSnapshot` (spells, attacks/actions, features/traits, inventory items, etc.) and how missing fields are represented for custom characters.
- **Update and orphan cleanup lifecycle**: Define how snapshots refresh when a character is edited, re-synced from D&D Beyond, unlinked, or deleted from the campaign, and whether unreferenced derived snapshots are pruned automatically.
- **Visibility boundaries**: Confirm whether entries from GM-only or private actors remain excluded while all player character entries are shared with campaign peers.

## Tracking
- GitHub issue: #95
