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
- Replace single-map scenes completely with **multi-map scenes** as the sole scene format in SQLite schema v15 (`maps`, `scenes`, `scene_maps`), automatically migrating existing v1–v14 databases inside a transaction with no legacy single-map runtime format retained.
- Separate the campaign map library (`MapRecord`) from scene composition (`SceneRecord`) and placed map copies (`SceneMapPlacement`). Store default grid settings on `MapRecord` (editable via `Edit` in the Campaign Maps modal) and independent per-placement grid calibration seeded from those defaults when placed.
- Require a quick **double-click** (GM-only) to select and drag a placed map on the canvas, opening a compact floating selected-map menu with `Done`, `Move tokens with map` (defaulting to off and resetting on deselect), `Bring Forward`/`Send Back`, `Scale` + `Reset`, per-placement `Grid`, and `Remove from Scene`.
- Allow users to create any number of scenes with arbitrary names via a dedicated **Scenes** HUD button beside **Maps** (create, rename, switch, delete with confirmation and last-scene guard, and a top-down `Placed Maps` layer list).
- Stream all unique active-scene map assets over P2P with active-scene download priority over inactive library maps.
- Shipped in PR #100 (closing GitHub issue #94, archiving `openspec/changes/archive/2026-12-25-multi-map-scenes/`), resolving [[OPEN-007 Multi-Map Scene Data Model and Canvas Semantics]].

## Rationale
- Tables frequently need multiple map regions active simultaneously (adjacent rooms, split areas, inset handouts, or layered locations) without forcing manual scene swaps.
- Keeping a single canonical scene format avoids long-term dual-path complexity in storage, rendering, and P2P replication.
- Gating canvas map movement behind a double-click prevents accidental drags while panning or moving tokens.
- Separating the campaign map library (**Map**) from scene composition (**Scenes**) keeps asset reuse straightforward across multiple scenes.

## Rejected
- **Keeping single-map scenes as a legacy mode**: Rejected to avoid maintaining two scene schemas and canvas interaction paths.
- **Single-click map dragging on the canvas**: Rejected because it risks accidental map repositioning during routine camera panning and token placement.
