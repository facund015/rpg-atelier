# Proposal

## Why

The battlemap canvas currently supports pan/zoom, multi-map scenes, a straight-line ruler, and Fog of War, but tabletop groups still lack geometric area measurement templates, quick shared attention pings, and persistent freehand map annotations. Adding these three overlays resolves GitHub Issue #127 and completes the core collaborative canvas toolset without introducing cloud dependencies or extra rendering frameworks.

## What Changes

- Add an interactive **AoE template** tool (`AoE`) supporting `Circle`, `Cone` (preset angles `53°`, `60°`, and `90°`), `Line` (configurable width in grid cells), and `Square` shapes with color swatches, grid-aware snapping (reusing cell-center and vertex proximity snapping with `Alt` free-form bypass), live unit/cell readouts, drag-to-move, and deletion/undo/clear controls.
- Add an interactive **freehand drawing** tool (`Draw`) with `Pen` and `Erase` modes, color swatches, world-space stroke width (`2..=16 px`), point decimation, live stroke preview, and deletion/undo/clear controls.
- Add **ephemeral animated map pings** triggered from any tool via `Shift+Click` or via stationary long-press (`>= 0.35 s`) in `Select`, rendering fading concentric rings with peer color and nickname above tokens and fog. GM and Co-GM `Shift+Alt+Click` pulls connected peers' cameras to the pinged world coordinate.
- Allow all connected peers (GM, Co-GM, and players) to place templates and draw strokes, stamped with `owner_peer_id` so players manage their own items while GM and Co-GM can move, erase, delete, or clear any item (`Clear All`).
- Persist both AoE templates and freehand drawings per scene in SQLite schema v18 (`scenes.overlays_json`) and synchronize them live via atomic owner-enforced P2P operations. Keep pings strictly ephemeral with per-peer rate limiting (`300 ms`).

### Out of Scope

- Text annotations and label callouts on the canvas.
- Geometric primitives beyond `Circle`, `Cone`, `Line`, `Square`, and freehand strokes.
- Automated token targeting or effect application from placed templates.
- Per-template or per-stroke visibility toggles (Fog of War handles player occlusion).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `battlemap-canvas`: Add geometric AoE templates (placed in `AoE`, selected/moved/deleted in `Select` with a `Selected AoE` edit menu), persistent freehand drawing layers, ephemeral animated map pings with optional GM/Co-GM camera pull, Fog of War z-order occlusion for overlays, and a compact bottom HUD toolbar that remains non-overlapping across `900..=1360` widths.
- `campaign-storage`: Persist per-scene `SceneOverlays` (AoE templates and freehand drawings) in SQLite schema v18 (`scenes.overlays_json`) with sanitization, bounds enforcement, and safe migration from schema v1–v17 databases.
- `desktop-shell`: Add a read-only `Keybinds` tab in `General Settings` listing map ping, canvas navigation, and tool shortcuts (remappable keybinds tracked in Issue #138).
- `p2p-lobby`: Add atomic owner-enforced overlay mutation requests/broadcasts (including `UpdateTemplate`) and rate-limited ephemeral ping broadcasts with GM/Co-GM-only `pull_camera` enforcement.

## Impact

- New module: `crates/atelier-core/src/overlays.rs` (exported from `crates/atelier-core/src/lib.rs`).
- Storage: `crates/atelier-core/src/campaign.rs` (`SCHEMA_VERSION = 18`, `scenes.overlays_json`, `migrate_v17_to_v18`, `update_scene_overlays`, `SceneRecord.overlays`).
- Networking: `crates/atelier-net/src/protocol.rs` and `crates/atelier-net/src/session.rs` (new `ClientRequest`, `ServerBroadcast`, and `NetEvent` variants, owner enforcement, and ping rate limiter).
- Desktop UI and canvas: `crates/atelier-app/src/canvas.rs` and `crates/atelier-app/src/main.rs` (`CanvasTool::{Template, Draw}`, floating tool menus, ping animation state machine, persistence/network wiring, and HUD layout updates).
- No new crate dependencies; preserves `--no-default-features` builds and cross-platform native rendering.
