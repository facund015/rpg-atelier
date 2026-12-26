---
id: OPEN-007
type: open-question
status: resolved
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

## Resolution
Resolved and shipped in PR #100 (`openspec/changes/archive/2026-12-25-multi-map-scenes/`, closing GitHub issue #94):
- **Existing campaign handling**: SQLite schema v15 automatically migrates v1–v14 databases transactionally (`migrate_v14_to_v15`), converting imaged scenes into `maps` + `(0, 0)` `scene_maps` placements at scale `1.0` and blank scenes into zero-placement scenes while preserving IDs, tokens, actors, logs, and camera state. Earlier 7-column v15 `scene_maps` tables auto-upgrade and backfill from `maps`.
- **World coordinates and per-placement grids**: Each `SceneMapPlacement` stores its world origin, scale, z-index, and independent grid calibration seeded from `MapRecord` defaults when placed. Each `Zone` placement clips its grid to its transformed bounds; token sizing, snapping, and ruler measurement follow the topmost map under the pointer and fall back to free-form on gridless or empty canvas space.
- **Z-order, scale, and selection feedback**: GM-only quick double-click highlights and drags a placed map with a compact floating selected-map menu (`Done`, `Move tokens with map` defaulting to off and resetting on deselect, `Bring Forward`/`Send Back`, `Scale` + `Reset`, per-placement `Grid`, and `Remove from Scene`). The `Scenes` modal lists `Placed Maps` top-down (frontmost at top) with reorder, focus, select, and remove controls.
- **P2P active-scene asset priority**: `Welcome` and `SceneUpdated` enumerate all unique active-scene map asset hashes (`active_assets: Vec<AssetRef>`) so peers prioritize downloading active-scene blobs before inactive library maps while reusing the bounded local LRU disk cache.

## Tracking
- GitHub issue: #94 (closed by PR #100)
