# Design

## Context

See `proposal.md` for motivation and scope. `crates/atelier-core/src/grid.rs` already provides `snap_to_cell_center` and `snap_to_vertex` for `GridKind::Square`, `GridKind::Hex`, and `GridKind::None`. In `crates/atelier-app/src/canvas.rs`, `CanvasState` currently holds `ruler_snap_mode: RulerSnapMode` and requires toggling `Center`/`Vertex` manually via the bottom HUD pill or holding `Shift`.

## Goals / Non-Goals

**Goals:**
- Reuse existing grid geometry helpers via one pure `snap_to_nearest_center_or_vertex` function in `atelier-core`.
- Snap start and end ruler endpoints independently by proximity and preview the snapped target on hover before dragging.
- Simplify the bottom toolbar by removing the redundant `Center`/`Vertex` pill and `Shift` override.

**Non-Goals:**
- Changing token drag snapping (stays cell-center) or Fog of War snapping (stays grid-vertex).

## Decisions

### 1. Proximity Helper (`crates/atelier-core/src/grid.rs`)
- Add `pub fn snap_to_nearest_center_or_vertex(x: f32, y: f32, grid: GridKind, cell_size: f32, offset_x: f32, offset_y: f32) -> (f32, f32)`:
  - Returns `(x, y)` unchanged when `grid == GridKind::None`.
  - Computes `center = snap_to_cell_center(...)` and `vertex = snap_to_vertex(...)`.
  - Compares squared Euclidean distances and returns `center` when `center_dist_sq <= vertex_dist_sq` (deterministic tie-break toward cell center), else `vertex`.

### 2. Independent Per-Endpoint Snapping & Hover Preview (`crates/atelier-app/src/canvas.rs` & `main.rs`)
- Remove `RulerSnapMode`, `CanvasState.ruler_snap_mode`, `Shift` flipping, and the `Center`/`Vertex` button from `hud_bottom_tools` in `main.rs`.
- Simplify `CanvasState::snap_ruler_world(&self, world: Pos2, scene: &SceneRecord, maps: &[MapRecord], free_measure: bool) -> Pos2` to delegate to `snap_to_nearest_center_or_vertex`.
- When `self.tool == CanvasTool::Ruler && self.ruler_start.is_none() && !space_held && self.snap_to_grid && !alt_held`, if `response.hover_pos()` hits a gridded placement, draw a crisp `4.5 px` golden ring + translucent fill (`theme::ruler_gold()`) at the snapped screen coordinate so the user sees whether the ruler will anchor to a center or vertex before clicking.

## Risks / Trade-offs

- **Risk: Exact midpoint ties between a cell center and vertex flickering** → Mitigation: deterministic `<=` tie-break favoring cell center.
- **Risk: Visual clutter while hovering** → Mitigation: render the `4.5 px` preview marker only while `CanvasTool::Ruler` is active, grid snap is on, `Alt` is not held, and no drag is in progress.
