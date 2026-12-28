# Proposal

## Why

On macOS, when a GM hosts a P2P lobby in fullscreen and switches to another Space or unfocuses the window, AppKit/winit stops delivering `RedrawRequested` frames for occluded windows and macOS App Nap throttles unfocused timers. Because `AtelierApp::process_net_events()` currently runs only inside `eframe::App::ui()`, incoming player and Co-GM actions (token moves, dice rolls, sheet edits, combat actions, offline drafts, Co-GM actions, asset uploads, and inbound sync events) stall until the GM refocuses the window.

## What Changes

- Wrap `AtelierApp` in a thin `AtelierAppShell` implementing `eframe::App` around `Arc<Mutex<AtelierApp>>` with a dedicated event-driven background host pump thread woken via `Condvar` when `NetBridge` or D&D Beyond inbound sync delivers events, plus a `250 ms` fallback timeout only while actively hosting (indefinite sleep / zero wakeups when idle or connected as a player).
- Enable `rhai`'s built-in `"sync"` feature (`rhai = { version = "1", features = ["sync"] }`) so `SystemPack` and `AtelierApp` are `Send`, reusing every authoritative host handler with zero duplicated logic and zero new external crate dependencies.
- Add a cross-platform RAII `HostActivityGuard` (`crates/atelier-app/src/host_activity.rs`) that acquires a macOS `NSProcessInfo` activity assertion (`NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical`) when hosting starts and releases it via `endActivity:` when hosting stops, on `NetEvent::HostStopped`, on campaign close, or on app exit. Keep `objc2` and `objc2-foundation` enabled on macOS even under `--no-default-features`, while keeping `objc2-app-kit` and `objc2-web-kit` strictly gated behind `ddb-webview` (`DEC-014`).
- Reconcile UI state seamlessly when the GM window regains focus via the single shared `AtelierApp` instance, keeping GPU texture uploads strictly on the main UI thread inside `render_ui`.

## Capabilities

### New Capabilities

(None)

### Modified Capabilities

- `p2p-lobby`: Add a requirement guaranteeing that actively hosted lobbies process incoming peer and Co-GM requests, persist SQLite updates, acknowledge uploads, and broadcast changes on a background loop decoupled from UI paint frames, with OS background-activity assertions acquired during hosting and released cleanly when hosting stops.

## Impact

- `Cargo.toml`: Enable `"sync"` feature on `rhai` and `"NSProcessInfo"` feature on `objc2-foundation`.
- `crates/atelier-app/Cargo.toml`: Make `objc2` and `objc2-foundation` non-optional macOS dependencies so `HostActivityGuard` compiles under both default and `--no-default-features` builds.
- `crates/atelier-app/src/host_activity.rs` (new): Cross-platform RAII `HostActivityGuard` wrapping `NSProcessInfo` on macOS and a lightweight tracking guard on Windows/Linux.
- `crates/atelier-app/src/main.rs`: Add `AtelierAppShell`, `process_background_host_tick`, split `net_wakeup` / `ui_repaint` callbacks, manage `host_activity_guard` lifecycle across `start_hosting`/`stop_hosting`/`close_campaign`/`HostStopped`/`on_exit`, and add automated background-host tests.
- Zero changes to SQLite schema or `atelier-net` wire protocol.
