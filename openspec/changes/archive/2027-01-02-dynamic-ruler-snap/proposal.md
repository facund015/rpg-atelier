# Proposal

## Why

Issue #135 requests switching the ruler's snap reference point dynamically between cell center and grid vertex based on pointer position. Today users must manually toggle the `Center`/`Vertex` pill or hold `Shift` while measuring, which adds friction during tactical play when switching between cell-to-cell, corner-to-corner, and cell-to-corner distances.

## What Changes

- **Dynamic Proximity Snap Helper (`atelier-core`)**:
  - Add `snap_to_nearest_center_or_vertex` in `crates/atelier-core/src/grid.rs` supporting `GridKind::Square`, `GridKind::Hex`, and `GridKind::None` passthrough (breaking exact midpoint ties toward cell center).
- **Independent Per-Endpoint Ruler Snapping & Hover Preview (`atelier-app`)**:
  - Update `CanvasState::snap_ruler_world` in `crates/atelier-app/src/canvas.rs` so both ruler start and end independently snap to whichever of cell center or grid vertex is closest to the pointer when `snap_to_grid` is enabled and `Alt` is not held.
  - Render a live hover snap preview indicator at the targeted cell center or grid vertex while `CanvasTool::Ruler` is active before dragging begins.
- **Simplify Bottom Toolbar**:
  - Remove `RulerSnapMode`, `CanvasState.ruler_snap_mode`, `Shift` flip handling, and the manual `Center`/`Vertex` toggle pill from `hud_bottom_tools` in `crates/atelier-app/src/main.rs` while keeping `Snap` and `Alt` free-form measurement.

### Out of Scope

- Token drag snapping (remains cell center).
- Fog of War snapping (remains grid vertex).
- AoE templates, map pings, and freehand drawing (Issue #127).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `battlemap-canvas`: Update the interactive ruler requirement to snap each endpoint dynamically to the nearest cell center or grid vertex based on pointer position, add a live hover snap preview indicator, and remove the manual `Center`/`Vertex` toggle pill.

## Impact

- `crates/atelier-core/src/grid.rs`: Add `snap_to_nearest_center_or_vertex` + unit tests.
- `crates/atelier-app/src/canvas.rs`: Remove `RulerSnapMode` and `ruler_snap_mode`, switch `snap_ruler_world` to dynamic proximity snapping, draw hover snap marker, update/add ruler tests.
- `crates/atelier-app/src/main.rs`: Remove `RulerSnapMode` import and bottom-bar `Center`/`Vertex` pill.
- Zero SQLite schema changes, zero P2P protocol changes, zero new dependencies.
