---
id: OPEN-007
type: open-question
status: open
order: 7
tags:
  - open-question
  - scenes
  - battlemap
  - storage
  - networking
related:
  - "[[_Open-Questions-MOC]]"
  - "[[DEC-015 Multi-Map Scenes]]"
  - "[[DEC-010 Asset Sync and Caching]]"
  - "[[DEC-006 MVP v0.1 Scope]]"
---

# OPEN-007: Multi-Map Scene Data Model and Canvas Semantics

## Question
How should multi-map scene storage, canvas interaction, grid/ruler behavior, and P2P asset prioritization work once [[DEC-015 Multi-Map Scenes]] replaces single-map scenes?

## Open Design Points
- **Existing campaign handling**: Decide whether to migrate existing single-map campaign SQLite rows into one-placement multi-map scenes on open or perform a clean schema break (no legacy format retained at runtime either way).
- **World coordinates and per-map grids**: Define scene world-space coordinates, snap precedence when tokens sit on overlapping maps or empty canvas space, and ruler measurement units across maps with different grid sizes or grid kinds.
- **Z-order, scale, and selection feedback**: Specify draw order controls (bring forward / send back), optional map scaling/resizing, and the visual selection state and deselection trigger after the GM double-clicks a map to move it.
- **P2P active-scene asset priority**: Extend [[DEC-010 Asset Sync and Caching]] priority rules so all map assets placed in the active multi-map scene are fetched before inactive scene maps.

## Tracking
- GitHub issue: #94
