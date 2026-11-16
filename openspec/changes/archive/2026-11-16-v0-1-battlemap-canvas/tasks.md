# Tasks

## 1. Dependencies & Grid Geometry (`atelier-core`)

- [x] 1.1 Add `blake3` and `image` (PNG/JPEG/WebP features) to workspace `Cargo.toml` and `atelier-core`/`atelier-app`, and verify `cargo check --workspace` succeeds.
- [x] 1.2 Implement pure grid geometry helpers (`GridKind`, square and pointy-top hex snapping, pixel-to-cell distance measurement, and optional image decode/downscale validation) in `atelier-core`, and verify unit tests cover square snap, hex snap, distance math, and corrupt image rejection.

## 2. Schema v2 Migration, Assets, & Token CRUD (`atelier-core`)

- [x] 2.1 Implement schema v1-to-v2 migration, content-addressed `assets` table persistence (`blake3` deduplication), scene grid/map updates, and token create/move/update/delete operations in `atelier-core::campaign`, and verify unit tests cover v1 migration, duplicate asset deduplication, scene updates, and token persistence across reopen.

## 3. Battlemap Canvas & Desktop Workspace (`atelier-app`)

- [x] 3.1 Implement `crates/atelier-app/src/canvas.rs` with camera pan/cursor-zoom/reset, map GPU texture caching, `square`/`hex`/`none` grid rendering, distance ruler overlay, and token drag/snap/selection rendering, and verify unit tests cover world/screen camera transforms.
- [x] 3.2 Integrate the battlemap toolbar, token inspector controls, file drop / path map import, and right-hand dice/log side panel into `crates/atelier-app/src/main.rs`, and verify `cargo build -p atelier-app` succeeds cleanly.

## 4. Integration Check

- [x] 4.1 Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` and verify zero warnings or test failures.
