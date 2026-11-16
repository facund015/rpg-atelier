# Tasks

## 1. Reliable Token Grab, Drag & Hover Feedback (`canvas.rs`)

- [x] 1.1 Update `CanvasState` (`hovered_token_id`, `drag_grab_offset`) and `hit_test_token` in `crates/atelier-app/src/canvas.rs` to enforce a `14.0 px` minimum screen-space hit target, acquire grabs on `press_origin`, compute anchored token positions from pointer world coordinates, draw hover feedback in `draw_tokens`, and set `CursorIcon::Grab` / `Grabbing`; verify with unit tests in `canvas.rs` covering zoomed-out hit-testing and offset-anchored fast edge grabs.

## 2. Mousepad / Trackpad Navigation & Toolbar Toggle (`canvas.rs`, `main.rs`)

- [x] 2.1 Add `CanvasInputMode` (`Trackpad`, `Mouse`) to `crates/atelier-app/src/canvas.rs`, handle pinch `zoom_delta()`, `Ctrl`/`Cmd` + scroll zoom, and two-finger `smooth_scroll_delta` panning, and expose the `Trackpad` / `Mouse` mode switch in `hud_bottom_tools` (`crates/atelier-app/src/main.rs`); verify camera pinch/scroll helper tests plus `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and strict OpenSpec validation pass.

## Workflow follow-up

- Sync `battlemap-canvas` spec, archive `v0-1-canvas-ergonomics`, commit, push, and open a PR onto `main` referencing issues #5 and #6.
