# Proposal

## Why

Grabbing and dragging tokens currently misses fast edge clicks and zoomed-out tokens (GitHub issue #5), while canvas scroll handling treats all scroll input as aggressive zoom instead of supporting trackpad pan and pinch gestures (GitHub issue #6). Addressing both makes token manipulation and camera navigation dependable on both mice and laptop trackpads.

## What Changes

- Acquire token grabs on pointer-down (`press_origin`) using a minimum screen-space hit radius (`>= 14 px`), anchor drag offsets to prevent jump/drift, and render hover/grab ring and cursor feedback.
- Handle native pinch-to-zoom (`zoom_delta()`) and modifier + scroll (`Ctrl`/`Cmd` + scroll) cursor-centered zoom cleanly.
- Add an input mode toggle (`Trackpad` vs `Mouse`) in the bottom canvas toolbar so two-finger scroll pans smoothly in `Trackpad` mode while traditional wheel-zoom remains one click away in `Mouse` mode alongside `Middle`/`Secondary`/`Space+Primary` drag.

## Capabilities

### New Capabilities
*(none — refines `battlemap-canvas` interaction behavior)*

### Modified Capabilities
- `battlemap-canvas`: Acquire token drags reliably from pointer-down with minimum screen hit size and grab offset anchoring, and add pinch-to-zoom plus selectable trackpad pan / mouse wheel navigation.

## Impact

- `crates/atelier-app/src/canvas.rs`: `CanvasInputMode`, `hovered_token_id` and `drag_grab_offset` state, `hit_test_token` zoom-aware radius, `press_origin` grab acquisition, `zoom_delta()` / modifier-scroll / trackpad pan handling, hover visuals/cursors, and unit tests.
- `crates/atelier-app/src/main.rs`: Compact `Trackpad` / `Mouse` mode selector inside `hud_bottom_tools`.
