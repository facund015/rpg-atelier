# Tasks

## 1. Core Grid Helper

- [x] 1.1 Add `snap_to_nearest_center_or_vertex` to `crates/atelier-core/src/grid.rs` supporting `Square`, `Hex`, and `None` (breaking midpoint ties toward cell center) with unit tests; verify with `RUSTFLAGS="-D warnings" cargo test -p atelier-core grid::tests`.

## 2. Dynamic Ruler Snapping & Hover Preview

- [x] 2.1 Remove `RulerSnapMode`, `CanvasState.ruler_snap_mode`, `Shift` flipping, and the manual `Center`/`Vertex` button from `crates/atelier-app/src/canvas.rs` and `crates/atelier-app/src/main.rs`; update `snap_ruler_world` to snap each endpoint independently via `snap_to_nearest_center_or_vertex`, render the `4.5 px` golden hover snap preview indicator while hovering in `CanvasTool::Ruler` with snap active and `Alt` not held, and update/add ruler unit and headless UI tests; verify with `RUSTFLAGS="-D warnings" cargo test -p atelier-app canvas::`.

## 3. Full Verification

- [x] 3.1 Run `RUSTFLAGS="-D warnings" cargo test -p atelier-core && RUSTFLAGS="-D warnings" cargo test -p atelier-app && RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features` and confirm all pass with zero warnings.
