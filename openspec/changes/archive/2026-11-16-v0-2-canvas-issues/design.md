# Design: Ruler Grid Snapping and Auto Input Mode Detection

## Ruler Snapping (`grid.rs` & `canvas.rs`)
- **Square vertices**: For grid spacing `size = cell_size.max(8.0)` and offset `(ox, oy)`, vertices lie at `(ox + round((x - ox) / size) * size, oy + round((y - oy) / size) * size)`.
- **Hex vertices**: Pointy-top hex vertices match `draw_grid` (`radius = size / sqrt(3)`, angles `PI/6 + k * PI/3`). Since `snap_to_cell_center` maps any point `(x, y)` to the center `(cx, cy)` of its Voronoi hex, checking the 6 vertices of `(cx, cy)` and picking minimum squared distance yields the exact nearest hex corner in O(1) without search grids or drift from `draw_grid`.
- **Ruler controls**: Add `RulerSnapMode::{Center, Vertex}` on `CanvasState::ruler_snap_mode`. `hud_bottom_tools` reveals a compact `Center` / `Vertex` toggle pill only when `tool == CanvasTool::Ruler && snap_to_grid`. `Shift` temporarily toggles center/vertex while dragged; `Alt` temporarily bypasses snap for free-form measuring.

## Input Mode Auto-Detection (`canvas.rs` & `main.rs`)
- **Variants**: `CanvasInputMode` adds `#[default] Auto` alongside `Trackpad` and `Mouse`. Clicking the HUD mode button cycles `Auto -> Trackpad -> Mouse -> Auto`, displaying `Auto (Trackpad)` or `Auto (Mouse)` to surface live classification.
- **Classification & hysteresis**: Inspect `egui::Event::MouseWheel { unit, delta, .. }` and pinch `zoom_delta`. Pinch gestures and `MouseWheelUnit::Point` events classify as `Trackpad`; discrete vertical `MouseWheelUnit::Line` events (`delta.x.abs() < 1e-3`) classify as `Mouse`. When `Auto` already has an active scroll timestamp (`dt <= 0.25s`), device switching is suppressed mid-gesture (except explicit `Zoom` pinch) so momentum or vertical frames during diagonal swipes never flicker between panning and zooming.
