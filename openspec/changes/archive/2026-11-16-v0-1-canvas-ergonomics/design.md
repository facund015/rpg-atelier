# Design

## Context

`CanvasState::show` and `handle_token_input` in `crates/atelier-app/src/canvas.rs` currently trigger token grabs on `drag_started_by` (after pointer threshold movement), compute hit radii strictly in world space, integrate drag deltas instead of anchoring grab offset, and route all `smooth_scroll_delta.y` events to `camera.zoom_at`. See GitHub issues #5 and #6.

## Goals / Non-Goals

**Goals:**
- Guarantee single-click and fast-drag token acquisition even near token edges or at minimum zoom (`0.15x`).
- Provide ergonomic trackpad navigation (`Trackpad` mode: two-finger pan + pinch / `Ctrl`/`Cmd`+scroll zoom) while keeping `Mouse` mode one click away in `hud_bottom_tools`.
- Keep unit tests pure and headless-friendly by exposing testable helpers for hit-testing, grab offset math, and camera scroll/pinch math.

**Non-Goals:**
- Multi-token box selection or touch multi-finger drag beyond `egui`'s native `zoom_delta()` and `smooth_scroll_delta`.
- Persisting input mode preference to disk (session defaults to `Trackpad` with instant toolbar toggle).

## Decisions

1. **Press-origin token acquisition & anchored offset**
   - *Choice*: Store `hovered_token_id: Option<i64>` and `drag_grab_offset: Vec2` in `CanvasState`. On pointer-down (`primary_pressed()`) or drag-start fallback, resolve initial contact using `press_origin` (`ui.input(|i| i.pointer.press_origin())`), hit-test with `effective_radius = (token_world_radius).max(14.0 / camera.zoom)`, record `drag_grab_offset = pointer_world - token_pos`, and update token position as `pointer_world - drag_grab_offset` while dragging.
   - *Rationale*: Checking `press_origin` prevents losing perimeter clicks during fast cursor movement before `egui` crosses its drag threshold, and subtracting `drag_grab_offset` eliminates pointer drift/jumping regardless of frame drops or snap threshold.

2. **Trackpad & Mouse input mode (`CanvasInputMode`)**
   - *Choice*: Default to `CanvasInputMode::Trackpad` (`smooth_scroll_delta` pans `center -= delta / zoom`), with `zoom_delta() != 1.0` and `(modifiers.command || modifiers.ctrl) + scroll.y` always zooming at cursor in both `Trackpad` and `Mouse` modes. Expose a compact `Trackpad` / `Mouse` button in `hud_bottom_tools` so mouse users get bare scroll-wheel zoom in one click.
   - *Rationale*: Prevents runaway unintended zooming from laptop two-finger scrolls out of the box without sacrificing classic mouse wheel zoom.

## Risks / Trade-offs

- **Desktop mouse users wanting bare wheel zoom immediately** → Toggle button sits visibly in `hud_bottom_tools` next to `Snap` and `100%`, and `Ctrl`/`Cmd` + wheel zooms in `Trackpad` mode as well.
