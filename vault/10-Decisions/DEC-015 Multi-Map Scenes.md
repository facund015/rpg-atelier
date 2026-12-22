---
id: DEC-015
type: decision
status: decided
tags:
  - decision
  - scenes
  - battlemap
  - ui
  - roadmap
related:
  - "[[_Decisions-MOC]]"
  - "[[DEC-006 MVP v0.1 Scope]]"
  - "[[DEC-010 Asset Sync and Caching]]"
  - "[[DEC-012 UI Design Language and Visual Polish]]"
  - "[[OPEN-007 Multi-Map Scene Data Model and Canvas Semantics]]"
---

# DEC-015: Multi-Map Scenes

## Choice
- Replace single-map scenes completely with **multi-map scenes** as the sole scene format. The previous single-map scene format will not be retained alongside it.
- Each scene can hold any number of maps drawn from the campaign's map library. Each placed map retains its own optional grid configuration and can be positioned freely on the scene canvas by the GM.
- Require a quick **double-click** (GM-only) to select and drag a placed map on the canvas so maps are not moved accidentally during normal play or token interaction.
- Allow users to create any number of scenes with arbitrary names.
- Add a dedicated **Scenes** HUD button beside the existing **Map** button to house scene management (create, rename, switch, delete). Keep adding maps to the campaign through the existing **Map** flow, then placing them into the currently loaded scene.
- Tracked in GitHub issue #94. Open implementation details are recorded in [[OPEN-007 Multi-Map Scene Data Model and Canvas Semantics]].

## Rationale
- Tables frequently need multiple map regions active simultaneously (adjacent rooms, split areas, inset handouts, or layered locations) without forcing manual scene swaps.
- Keeping a single canonical scene format avoids long-term dual-path complexity in storage, rendering, and P2P replication.
- Gating canvas map movement behind a double-click prevents accidental drags while panning or moving tokens.
- Separating the campaign map library (**Map**) from scene composition (**Scenes**) keeps asset reuse straightforward across multiple scenes.

## Rejected
- **Keeping single-map scenes as a legacy mode**: Rejected to avoid maintaining two scene schemas and canvas interaction paths.
- **Single-click map dragging on the canvas**: Rejected because it risks accidental map repositioning during routine camera panning and token placement.
