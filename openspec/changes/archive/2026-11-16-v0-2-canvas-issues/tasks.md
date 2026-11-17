# Tasks

- [x] 1.1 Implement `snap_to_vertex` in `crates/atelier-core/src/grid.rs` for `GridKind::Square`, `GridKind::Hex`, and `GridKind::None` with unit tests verifying offset alignment and hex corners.
- [x] 2.1 Implement `RulerSnapMode::{Center, Vertex}` and snapped ruler endpoint handling (`update_ruler_state`, `Alt` free-measure bypass, `Shift` target flip) in `crates/atelier-app/src/canvas.rs` plus unit tests for square/hex center, vertex, and free measurement.
- [x] 3.1 Implement `CanvasInputMode::Auto` (default) with `MouseWheelUnit` / pinch classification and 0.25s per-gesture hysteresis alongside manual `Trackpad` and `Mouse` modes in `crates/atelier-app/src/canvas.rs` plus unit tests covering auto-switch, hysteresis latching, and manual overrides.
- [x] 4.1 Wire the `Auto` navigation cycle label (`Auto (Trackpad)` / `Auto (Mouse)`) and `Ruler` snap-target pill (`Center` / `Vertex`) into `hud_bottom_tools` (`crates/atelier-app/src/main.rs`) and verify `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `npx --offline @fission-ai/openspec validate --strict "v0-2-canvas-issues"`.
