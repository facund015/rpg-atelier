# Design

## Context

See `proposal.md` and `vault/10-Decisions/DEC-006 MVP v0.1 Scope.md` / `DEC-010 Asset Sync and Caching.md`. Currently `atelier-core` has schema v1 (`schema_meta`, `campaigns`, `scenes`, `tokens`, `log_entries`) with only campaign create/open and `append_log`, while `atelier-app` renders only the top bar and dice/log panel.

## Goals / Non-Goals

**Goals:**
- Upgrade `atelier-core` SQLite storage to schema v2 (migrating v1 safely) with `assets`, extended `scenes` grid/map fields, and token color/CRUD operations.
- Hash imported map assets with `blake3` so local content-addressed IDs match future `iroh-blobs` P2P transfers (`DEC-010`).
- Build an `egui::Painter` 2D battlemap canvas in `atelier-app` supporting pan/zoom, PNG/JPEG/WebP map textures, square/hex/none grids, distance ruler, and token drag/snap/edit/delete.
- Keep zero extra dialog dependencies by supporting both a map file path input and `eframe`'s built-in file drag-and-drop (`ctx.input(|i| i.raw.dropped_files)`).

**Non-Goals:**
- P2P replication of map assets and token moves (`v0-1-p2p-lobby` will hook into these `atelier-core` models next).
- Fog of war, dynamic lighting, or multi-scene switcher UI (keep single active scene per campaign in this step; `scenes` table already supports multiple rows later).
- Native OS file picker crate (`rfd`) unless drag-and-drop plus path input proves insufficient.

## Decisions

### 1. Schema v2 Migration & `assets` Table (`atelier-core`)
- **Choice**: Bump `SCHEMA_VERSION` from `1` to `2` in `crates/atelier-core/src/campaign.rs`. When `CampaignStore::open` sees `version == 1`, run an atomic transaction adding `assets (hash TEXT PRIMARY KEY, mime TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, data BLOB NOT NULL)`, adding `grid_offset_x`, `grid_offset_y`, `unit_per_cell`, `unit_label`, `map_asset_hash` to `scenes`, and adding `color` (`TEXT NOT NULL DEFAULT '#3b82f6'`) to `tokens`, then update `schema_meta.version = 2`.
- **Rationale**: Keeps existing v1 `.sqlite` test campaigns working seamlessly while making each campaign file self-contained and BLAKE3-addressed for `DEC-010`.
- **Alternative rejected**: Breaking v1 files or storing raw filesystem paths in SQLite (paths break across machines and P2P players).

### 2. Map Decoding & Optional Downscaling on Import (`atelier-core` / `atelier-app`)
- **Choice**: Add `image` (`0.25`, `default-features = false`, `features = ["png", "jpeg", "webp"]`) and `blake3` (`1`) to workspace dependencies. Decode uploaded image bytes, optionally downscale if `max(width, height) > 4096` (preserving aspect ratio, storing PNG/WebP or original validated bytes), compute `blake3::hash(&bytes).to_hex()`, and upload RGBA pixels once into an `egui::TextureHandle` cached by asset hash.
- **Rationale**: `image` v0.25 is already present in `Cargo.lock` via `eframe`, and capping/caching GPU textures avoids per-frame decoding and excessive VRAM usage.
- **Alternative rejected**: Decoding images on every frame or storing uncompressed RGBA in SQLite.

### 3. World-to-Screen Camera & Pure Geometry Helpers (`atelier-app` + `atelier-core`)
- **Choice**: Represent the camera by `(pan: Vec2, zoom: f32)` in world pixels. Place pure math helpers (square snap-to-center, pointy-top hex axial/pixel snap, and grid-cell distance calculation) in a testable module (`atelier-core::grid` or `crates/atelier-app/src/canvas.rs` unit tests).
- **Rationale**: Keeps snapping, hex coordinates, and ruler math deterministically unit-tested without requiring a live GPU window.

### 4. Canvas Input Modes & Layout (`atelier-app`)
- **Choice**: Add a compact top tool strip (`Select/Move`, `Ruler`, `Snap to Grid`, `Grid: Square/Hex/None`, `Cell px`, `Reset View`, `+ Token`, `Load Map`) above the central `egui::CentralPanel` canvas, and move the dice roller + session log into a right-hand `egui::SidePanel::right`.
- **Interactions**:
  - Middle-drag or right-drag (or Left-drag on empty map while in `Pan` / holding Space) pans camera; scroll wheel zooms around pointer.
  - In `Select/Move` mode, left-dragging a token moves it live and persists `(x, y)` on pointer release (snapped to grid center if snap is enabled); clicking selects the token for inline rename/resize/color/delete controls.
  - In `Ruler` mode, left-dragging draws a measurement overlay showing pixel/cell and scaled unit distance (e.g. `3.0 cells / 15.0 ft`).
  - Dropping an image file onto the window imports it as the active scene's battlemap.

## Risks / Trade-offs

- **Large map images in SQLite** -> Validate max file/dimension bounds on import (cap dimension at 4096 px or reject invalid/corrupt images cleanly) so SQLite rows and GPU textures stay responsive.
- **Hex grid alignment ambiguity** -> Standardize on pointy-top hexes for v0.1 (`grid_size` = center-to-center or hex radius clearly documented and unit-tested).
