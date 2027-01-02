# Tasks

## 1. Core Overlay Model and SQLite Schema v18

- [x] 1.1 Create `crates/atelier-core/src/overlays.rs` (exported from `crates/atelier-core/src/lib.rs`) defining `AoeShape`, `AoeTemplate`, `FreehandStroke`, `SceneOverlays`, `SceneOverlayOp`, constants (`MAX_SCENE_TEMPLATES = 128`, `MAX_SCENE_DRAWINGS = 512`, `MAX_DRAWING_POINTS = 1024`, `MIN_STROKE_WIDTH = 2.0`, `MAX_STROKE_WIDTH = 16.0`), hex color normalization, stroke point decimation, `hit_test_template`, `hit_test_stroke`, and `SceneOverlays::apply_op` with ownership and cap enforcement; add unit tests covering geometry sanitization, decimation, hit-testing, and player vs GM/Co-GM mutation permissions and verify `RUSTFLAGS="-D warnings" cargo test -p atelier-core overlays`.
- [x] 1.2 Bump `SCHEMA_VERSION` to `18` in `crates/atelier-core/src/campaign.rs`, add `overlays_json TEXT NOT NULL DEFAULT ''` to `scenes`, implement `migrate_v17_to_v18` and `CampaignStore::update_scene_overlays`, add `#[serde(default)] pub overlays: SceneOverlays` to `SceneRecord`, and add storage tests covering round-trip persistence, sanitization, and v17-to-v18 migration; verify `RUSTFLAGS="-D warnings" cargo test -p atelier-core campaign`.

## 2. P2P Protocol and Session Routing

- [x] 2.1 Extend `crates/atelier-net/src/protocol.rs` with `ClientRequest::MutateSceneOverlay`, `ClientRequest::SendPing`, `ServerBroadcast::SceneOverlaysUpdated`, and `ServerBroadcast::PingEmitted`, keeping legacy `SceneRecord` JSON compatible via `#[serde(default)]`; add protocol round-trip and legacy-default unit tests and verify `RUSTFLAGS="-D warnings" cargo test -p atelier-net protocol`.
- [x] 2.2 Extend `crates/atelier-net/src/session.rs` with `NetEvent::RemoteMutateSceneOverlay` and `NetEvent::RemoteSendPing`, per-peer `300 ms` ping rate limiting, finite-coordinate validation, GM/Co-GM-only `pull_camera` gating, and `broadcast_all` forwarding for `SceneOverlaysUpdated` and `PingEmitted`; add loopback integration tests covering concurrent overlay ops, unauthorized cross-player delete/clear rejection, ping rate limiting, and player vs Co-GM `pull_camera` enforcement and verify `RUSTFLAGS="-D warnings" cargo test -p atelier-net`.

## 3. Canvas Interaction and Rendering

- [x] 3.1 Extend `crates/atelier-app/src/canvas.rs` with `CanvasTool::{Template, Draw}`, `AoeToolKind::{Circle, Cone, Line, Square}`, `DrawToolMode::{Pen, Erase}`, `ActivePing`, and `CanvasAction::{OverlayOpCommitted, PingRequested}`; implement AoE template placement (with `press_origin` anchoring, `snap_to_nearest_center_or_vertex` + `Alt` bypass, live unit/cell readouts, drag-to-move, selection, and `Delete`/`Backspace` removal) and freehand `Pen`/`Erase` modes with live preview and decimation.
- [x] 3.2 Implement ephemeral ping gestures (`Shift+Click` from any tool, GM/Co-GM `Shift+Alt+Click` camera pull, stationary `Select` long-press `>= 0.35 s` with `< 6 px` drift) and animated ring + nickname pill rendering above fog and tokens (`2.4 s` duration, repaint only while active); order committed templates and drawings below tokens and beneath opaque player Fog of War.
- [x] 3.3 Add `canvas::tests` unit tests covering Circle/Cone/Line/Square placement with snap and `Alt` bypass, template drag/delete ownership gating, freehand stroke decimation and erase, `Shift+Click` / `Select` long-press ping triggering and expiration without disrupting token drags, and Fog of War render z-order; verify `RUSTFLAGS="-D warnings" cargo test -p atelier-app canvas::`.

## 4. App HUD, Tool Menus, Persistence, and Network Wiring

- [x] 4.1 Wire `CanvasAction::OverlayOpCommitted`, `CanvasAction::PingRequested`, `NetEvent::RemoteMutateSceneOverlay`, `NetEvent::RemoteSendPing`, `ServerBroadcast::SceneOverlaysUpdated`, and `ServerBroadcast::PingEmitted` (including camera pull on the active scene) in `crates/atelier-app/src/main.rs`, handling local GM hosting, Co-GM delegation, standard players, and SQLite persistence identically through `handle_net_event`.
- [x] 4.2 Add compact `AoE` and `Draw` buttons to the bottom canvas toolbar and floating `AoE Templates` / `Drawing` menus (shape/angle/line-width presets, color swatches, `Pen`/`Erase`, stroke width slider, owner-scoped `Undo`/`Clear Mine`, and GM/Co-GM `Clear All`) reusing `show_selected_canvas_menu_area`; add UI/integration tests covering tool menu rendering, owner vs GM clear/undo, camera pull, persistence across reopen, and verify `hud_overlays_remain_non_overlapping_across_resize_sweep` passes across `900..=1360` widths via `RUSTFLAGS="-D warnings" cargo test -p atelier-app`.

## 5. Final Verification

- [x] 5.1 Run `RUSTFLAGS="-D warnings" cargo test -p atelier-core`, `RUSTFLAGS="-D warnings" cargo test -p atelier-net`, `RUSTFLAGS="-D warnings" cargo test -p atelier-app`, and `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features`, confirming all tests pass with zero warnings.

## 6. Post-Review Polish: Keybinds Tab, Organized AoE Menu, and Select-Tool Editing

- [x] 6.1 Create GitHub issue tracking remappable keybinds (`#138`) and add `SceneOverlayOp::UpdateTemplate` with ownership enforcement and unit tests in `crates/atelier-core/src/overlays.rs`; verify `RUSTFLAGS="-D warnings" cargo test -p atelier-core overlays`.
- [x] 6.2 Move AoE template selection, dragging (snapped with `Alt` bypass), and `Delete`/`Backspace` removal (gated on `!egui_wants_keyboard_input()`) into `CanvasTool::Select`, keep `CanvasTool::Template` dedicated to placement, and update `canvas::tests` in `crates/atelier-app/src/canvas.rs`.
- [x] 6.3 Add read-only `Keybinds` tab to `General Settings` (removing ping text from `AoE Templates` menu), reorganize `AoE Templates` into a 2×2 shape grid with 2-column `Undo`/`Clear Mine` and full-width GM `Clear All` (matching `Drawing`), add the floating `Selected AoE` edit menu (`render_selected_template_menu`), and extend UI/persistence tests in `crates/atelier-app/src/main.rs`.
- [x] 6.4 Synchronize OpenSpec planning artifacts (`proposal.md`, `specs/`, `design.md`, `tasks.md`), run `openspec validate "canvas-overlays-and-pings" --strict`, and verify `atelier-core`, `atelier-net`, `atelier-app`, and `--no-default-features` pass with `RUSTFLAGS="-D warnings"`.
