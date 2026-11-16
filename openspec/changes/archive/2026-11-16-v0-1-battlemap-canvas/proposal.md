# Proposal

## Why

The workspace currently provides local SQLite campaign creation, dice rolling, and a minimal window, but lacks the core tabletop canvas needed to run a Map-first session (`DEC-006`). Adding an interactive battlemap canvas with map image import, configurable grids, a distance ruler, and persistent tokens delivers the complete single-user tabletop experience before adding P2P networking.

## What Changes

- Add content-addressed map asset storage (`assets` table) and full scene/token CRUD persistence (plus schema v1-to-v2 migration) in `atelier-core`.
- Implement a 2D battlemap canvas inside `atelier-app` supporting smooth pan and cursor-centered zoom, imported map image rendering (PNG/JPEG/WebP), configurable square/hex/none grid overlays, and a distance ruler tool.
- Implement interactive token management on the canvas: spawn, drag-move (with snap-to-grid toggle), resize, relabel, color selection, and delete, persisted immediately to SQLite.
- Reorganize the `atelier-app` workspace layout so the battlemap canvas occupies the central viewport while the dice roller and session log live in a side panel.

## Capabilities

### New Capabilities
- `battlemap-canvas`: Interactive 2D tabletop canvas supporting map image rendering, pan/zoom camera, configurable square/hex/none grids, distance measurement ruler, and token placement and manipulation.

### Modified Capabilities
- `campaign-storage`: Extend local SQLite storage to persist content-addressed map assets, scene grid geometry, and token creation, movement, resizing, labeling, and deletion across restarts.
- `desktop-shell`: Integrate the interactive battlemap canvas and scene/token toolbar alongside the existing campaign bar and session dice log panel.

## Impact

- Modifies `crates/atelier-core/src/campaign.rs` (schema v2 migration, `assets` table, scene grid updates, token CRUD) and `crates/atelier-app/src/main.rs` (canvas rendering/input module + layout).
- Adds `image` (`0.25`, already in `Cargo.lock` via `eframe`, with PNG/JPEG/WebP decoding) and `blake3` (content hashing for `DEC-010` asset deduplication) to `Cargo.toml`.
