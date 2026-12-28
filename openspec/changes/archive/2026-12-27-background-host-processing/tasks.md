# Tasks

## 1. Crate Configuration for `Send` Host State and macOS Process Activity

- [x] 1.1 Enable `"sync"` on `rhai` and add `"NSProcessInfo"` to `objc2-foundation` features in `Cargo.toml`, and make `objc2` and `objc2-foundation` non-optional macOS dependencies in `crates/atelier-app/Cargo.toml` (keeping `objc2-app-kit` and `objc2-web-kit` gated behind `ddb-webview`). Verify with `cargo check --workspace` and `cargo check --workspace --no-default-features`.

## 2. Cross-Platform `HostActivityGuard`

- [x] 2.1 Add `crates/atelier-app/src/host_activity.rs` implementing RAII `HostActivityGuard` (`acquire(reason)` / `is_active()` / `Drop`) using `NSProcessInfo::beginActivityWithOptions_reason` (`UserInitiatedAllowingIdleSystemSleep | LatencyCritical`) and `endActivity:` on macOS, plus a lightweight no-op tracking guard on Windows and Linux. Include a unit test confirming `acquire` marks the guard active and dropping releases cleanly without panicking. Verify with `cargo test -p atelier-app host_activity`.

## 3. Background Host Pump and `AtelierAppShell`

- [x] 3.1 Wire `host_activity_guard: Option<HostActivityGuard>` and optional `host_pump_signal: Arc<HostPumpSignal>` on `AtelierApp` in `crates/atelier-app/src/main.rs`. Acquire `host_activity_guard` and set `hosting_active = true` in `start_hosting()`, release and set `hosting_active = false` in `stop_hosting()`, `close_campaign()`, and `NetEvent::HostStopped`. Add a compile-time `Send` assertion on `AtelierApp`.
- [x] 3.2 Implement `process_background_host_tick(&mut self) -> bool` on `AtelierApp` (draining `process_net_events()` and, under `feature = "ddb-auth"`, `poll_ddb_auth_and_sync()` when hosting without touching `egui::Context` or GPU textures) and wrap `AtelierApp` in `AtelierAppShell` (`eframe::App`) running an event-driven `Condvar` background host pump thread (indefinite wait while `!hosting_active`, `250 ms` fallback timeout while hosting, split `net_wakeup` vs. `ui_repaint` callbacks to avoid feedback loops, and clean stop/join/flush/shutdown ordering in `on_exit`). Verify with `cargo check --workspace` and `cargo check --workspace --no-default-features`.

## 4. Background Hosting Tests and Final Verification

- [x] 4.1 Add automated unit/integration tests in `crates/atelier-app/src/main.rs` verifying: (a) while hosting with zero `render_ui()` ticks, incoming `NetEvent::RemoteMoveToken`, `NetEvent::RemoteRollDice`, `NetEvent::RemoteUpdateActorSheet`, `NetEvent::RemoteGmAction`, and `NetEvent::RemoteAssetUpload` events are processed immediately by the background pump, persisted to SQLite, acknowledged, trigger `ui_repaint`, and appear cleanly when `render_ui()` next runs; and (b) `stop_hosting()`, `NetEvent::HostStopped`, and `close_campaign()` release `host_activity_guard` and clear `hosting_active`.
- [x] 4.2 Run `cargo test -p atelier-core`, `cargo test -p atelier-net` (outside sandbox if loopback UDP/TCP requires it), `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, and `openspec validate "background-host-processing"`, confirming zero failures and zero warnings.

## Workflow follow-up

- Test fullscreen Space switching manually on macOS while hosting a real peer session before closing Issue #114.
- Sync delta specs, archive `background-host-processing`, and open a PR onto `main` closing Issue #114 once implementation and verification pass.
