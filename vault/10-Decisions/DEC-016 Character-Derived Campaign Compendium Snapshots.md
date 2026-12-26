---
id: DEC-016
type: decision
status: decided
tags:
  - decision
  - compendium
  - characters
  - dndbeyond
  - legal
  - roadmap
related:
  - "[[_Decisions-MOC]]"
  - "[[DEC-009 State Authority and Offline Drafts]]"
  - "[[DEC-013 External Compendium Packs and Offline Character Import]]"
  - "[[DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView]]"
  - "[[REQ-005 Zero Cloud Campaign Storage]]"
  - "[[OPEN-008 Character-Derived Compendium Snapshot Lifecycle]]"
---

# DEC-016: Character-Derived Campaign Compendium Snapshots

## Choice
- Automatically populate a campaign's `compendium_snapshots` table with the structured elements present on every player character in that campaign (both D&D Beyond imports and custom or manually created characters).
- Reuse the existing GM-authoritative snapshot distribution pipeline defined in [[DEC-009 State Authority and Offline Drafts]] and [[DEC-013 External Compendium Packs and Offline Character Import]] so every player in the campaign has local P2P access to the required entries during play.
- Keep all published entries strictly as runtime user campaign data in local SQLite storage, preserving zero cloud storage ([[REQ-005 Zero Cloud Campaign Storage]]) and repository IP hygiene.
- Tracked in GitHub issue #95. Lifecycle and visibility details are resolved in [[OPEN-008 Character-Derived Compendium Snapshot Lifecycle]] and archived at `openspec/changes/archive/2026-12-26-character-compendium-snapshots/`.

## Rationale
- Fetching and linking the full external D&D Beyond source catalog is impractical because it would require retrieving and matching every upstream entry.
- Deriving campaign snapshots directly from the characters actually in the campaign covers the exact entries players need while working uniformly for both D&D Beyond imports and custom characters.
- Snapshot-on-campaign-membership fits the existing local-first `compendium_snapshots` design without adding external servers or runtime pack dependencies for players.

## Rejected
- **Linking or fetching the full external D&D Beyond source catalog**: Rejected as infeasible and brittle compared to extracting entries from active campaign characters.
