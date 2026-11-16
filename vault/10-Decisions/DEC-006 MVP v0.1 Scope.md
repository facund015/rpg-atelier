---
id: DEC-006
type: decision
status: decided
tags:
  - decision
  - mvp
  - roadmap
related:
  - "[[_Decisions-MOC]]"
  - "[[OPEN-001 MVP v0.1 Scope]]"
  - "[[DEC-003 Rendering Strategy]]"
  - "[[DEC-004 Hosting and Networking]]"
  - "[[REQ-002 GM-Hosted Desktop Lobby]]"
---

# DEC-006: MVP v0.1 Scope (Map-First)

## Choice
Build a **Map-first (Owlbear-style)** vertical slice for v0.1.

## Included in v0.1
- **P2P Lobby**: GM hosts campaign locally and shares an invite ticket; players connect by nickname and role (GM/Player).
- **Battlemap Canvas**: Image upload (PNG/JPEG/WebP), smooth pan/zoom camera, configurable grid (square, hex, or none), and distance ruler.
- **Tokens**: Spawn, move (grid-snap toggle), resize, label, and delete tokens with live state sync.
- **Dice & Log**: Shared dice roller supporting standard modifiers and dice pools (for D&D, Pathfinder, and Cortex) plus session chat log.
- **Local Persistence**: SQLite campaign store (`rusqlite`) on GM machine; content-addressed local asset cache on players.
- **Confirmed v0.1 Stack**: `eframe` + `wgpu`, `iroh` + `iroh-blobs`, `rusqlite`.

## Deferred Beyond v0.1
- Multi-system character sheets (see [[DEC-008 System Pack Depth and Rollout]]).
- Dynamic lighting, line-of-sight, and audio streaming.
- `egui_dock`, peer-to-peer asset seeding, and scripting (`mlua` / `Rhai`).
