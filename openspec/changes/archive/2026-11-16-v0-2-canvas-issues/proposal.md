# Change: Resolve Battlemap Canvas Issues (#18 and #20)

## Why

Two open battlemap ergonomics issues reduce tabletop speed and accuracy:
- **Issue #20**: `CanvasTool::Ruler` only measures between raw world cursor positions even when grid snapping is enabled, making cell-center and corner-to-corner distance checks approximate.
- **Issue #18**: `CanvasInputMode` only offers manual `Trackpad` and `Mouse` modes, forcing users who switch between laptop trackpad and external mouse to toggle modes manually.

## What Changes

- Add `snap_to_vertex` (grid intersections for `GridKind::Square`; nearest corner vertex for `GridKind::Hex`) alongside `snap_to_cell_center` in `atelier_core::grid`.
- Snap `ruler_start` and `ruler_end` in `CanvasState` to either cell centers or grid vertices (`RulerSnapMode::{Center, Vertex}`) when `snap_to_grid` is active on a non-`None` grid, with Shift temporarily toggling center/vertex and Alt holding free-form measurement, plus a compact snap-target pill in `hud_bottom_tools` while Ruler is active.
- Add `CanvasInputMode::Auto` (default) alongside `Trackpad` and `Mouse` overrides, classifying `Event::MouseWheel` (`MouseWheelUnit::Point` / 2D scroll / pinch `Zoom` -> Trackpad; `MouseWheelUnit::Line` discrete vertical ticks -> Mouse) with per-gesture cooldown hysteresis so rapid/diagonal trackpad swipes never flicker mid-gesture.

## Impact

- `crates/atelier-core/src/grid.rs`
- `crates/atelier-app/src/canvas.rs`
- `crates/atelier-app/src/main.rs`
- `openspec/specs/battlemap-canvas/spec.md`
