# Design

## Context

See `proposal.md` for motivation. On macOS, a fullscreen window placed on an inactive Space is occluded by AppKit/winit and stops receiving `RedrawRequested` callbacks even after `egui::Context::request_repaint()`. macOS App Nap additionally throttles unfocused apps that hold no process-activity assertion.

Inspecting `crates/atelier-app/src/main.rs` confirms that `process_net_events()` and all 18 authoritative `NetEvent::Remote*` host handlers (plus `poll_ddb_auth_and_sync()` for optional inbound D&D Beyond roll/sheet sync) operate strictly on SQLite (`CampaignStore`), in-memory `CampaignSnapshot`, and `NetBridge` channels—none of them touch `egui::Context`, `wgpu`, or AppKit UI APIs. The only non-`Send` field preventing `AtelierApp` from crossing threads today is `SystemPack`'s `rhai::Engine`/`rhai::AST` (solved by enabling `rhai`'s built-in `"sync"` feature) and `egui::TextureHandle` maps (which are already `Send` in `eframe 0.34` and remain touched only on the main UI thread inside `render_ui`).

## Goals / Non-Goals

**Goals:**
- Keep hosted P2P lobby processing responsive on macOS (fullscreen Space switch, unfocused, minimized), Windows 11, and Linux regardless of UI repaint cadence.
- Opt out of macOS App Nap throttling strictly while actively hosting a P2P lobby, releasing the assertion cleanly on stop, close, failure, or exit.
- Reuse every existing authoritative host handler with zero duplicated code or protocol changes.
- Zero background CPU wakeups when idle or connected as a non-hosting player.

**Non-Goals:**
- Running `wgpu` rendering or GPU texture uploads on a background thread.
- Adding a headless CLI server binary.
- Background event pumping for regular remote players (non-hosts).

## Decisions

1. **`AtelierAppShell` + `Arc<Mutex<AtelierApp>>` + Condvar pump instead of extracting a `HostCore` struct**
   - Extracting a separate host struct would duplicate or refactor ~3,500 lines of `AtelierApp` methods touching `store`, `snapshot`, `active_pack`, `pending_draft_conflicts`, `persisted_co_gms`, `ddb_inbound_seen_events`, and `net`.
   - Wrapping `AtelierApp` in `AtelierAppShell` with `Arc<Mutex<AtelierApp>>` and enabling `rhai`'s `"sync"` feature keeps one canonical state instance, zero duplicated logic, and compile-time `Send` safety.
   - Alternative considered: spawning a dedicated `HostCore` actor communicating via snapshot diffs. Rejected due to high refactor surface and risk of state divergence between host and GM UI.

2. **Split `net_wakeup` vs. `ui_repaint` callbacks to avoid feedback loops**
   - `net_wakeup` (passed as `AtelierApp`'s `RepaintFn` to `NetBridge` and D&D Beyond workers) sets an atomic/mutex `pending_wakeup` flag, calls `Condvar::notify_one()`, and calls `ctx.request_repaint()`.
   - The background pump clears `pending_wakeup` before locking `AtelierApp`, executes `process_background_host_tick()`, releases the mutex, and calls `ui_repaint()` (`ctx.request_repaint()` only—never `notify_one()`) if events or mutations occurred.
   - This prevents self-retriggering wakeup loops while ensuring both immediate background handling and immediate UI redraw once focus returns.

3. **Zero polling when idle; bounded catch-up while hosting**
   - While `!hosting_active`, the pump blocks indefinitely on `Condvar::wait` (zero wakeups).
   - While `hosting_active`, the pump waits on `Condvar::wait_timeout(250 ms)`: incoming `NetEvent` messages wake it in `< 1 ms`, and the `250 ms` fallback catches any secondary state or timer-driven queue cleanly.
   - `start_hosting()`, `stop_hosting()`, `close_campaign()`, and `NetEvent::HostStopped` update `hosting_active` and notify the `Condvar` immediately.

4. **Cross-platform RAII `HostActivityGuard` (`crates/atelier-app/src/host_activity.rs`)**
   - On macOS, calls `NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical, &reason)` and stores the retained token; `Drop` calls `endActivity:`.
   - Keeps `objc2` and `objc2-foundation` non-optional on macOS in `crates/atelier-app/Cargo.toml` (adding `"NSProcessInfo"` to workspace `objc2-foundation` features) so App Nap opt-out works identically under both default features and `--no-default-features`, while `objc2-app-kit` and `objc2-web-kit` remain strictly gated behind `ddb-webview` (`DEC-014`).
   - On Windows and Linux, `HostActivityGuard` tracks active state cleanly as a no-op OS assertion with the same `is_active()` API for uniform lifecycle handling and testing.

5. **Main-thread GPU texture reconciliation**
   - Co-GM map and token portrait uploads arriving in the background persist asset bytes to SQLite and broadcast `PublishMap`/`PublishAsset`/`TokenUpdated` to connected peers immediately.
   - GPU textures (`sync_active_map_texture` and `sync_token_textures`) are reconciled safely on the main UI thread inside `render_ui` when the window next paints.

6. **Clean shutdown ordering**
   - `AtelierAppShell::on_exit` signals `pump_stop`, notifies the `Condvar`, and joins the background pump thread before locking `AtelierApp` to call `flush_active_scene_camera()`, drop `host_activity_guard`, and call `self.net.shutdown()`.

## Risks / Trade-offs

- **Mutex contention during active GM rendering** → Mitigation: `render_ui` only holds the mutex briefly per paint frame (map imports, image decodes, and file pickers already run off-thread), and when occluded `render_ui` does not run at all.
- **Unexpected non-`Send` field added to `AtelierApp` later** → Mitigation: Add a compile-time `fn assert_send<T: Send>()` check on `AtelierApp` inside `crates/atelier-app/src/main.rs`.
- **Poisoned mutex after a panic** → Mitigation: Recover gracefully via `.unwrap_or_else(|e| e.into_inner())` only during `on_exit` shutdown so OS activity assertions and `NetBridge` still release cleanly; stop the pump thread cleanly on panic rather than spinning.
- **Windows/Linux background throttling nuances** → Mitigation: The background thread runs outside `winit`'s `RedrawRequested` loop on all platforms; runtime verification on Windows 11 and Linux remains tracked under Issue #109.
