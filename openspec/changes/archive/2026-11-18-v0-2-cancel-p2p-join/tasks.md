# Tasks

- [x] 1.1 Update `NetBridge` and `run_client_with_preset` in `crates/atelier-net/src/session.rs` to retain the client task `JoinHandle`, abort in-flight dial/handshake attempts on `leave_lobby`, and filter late events from cancelled attempts using a client generation counter.
- [x] 1.2 Add `AtelierApp::cancel_join` and the **Cancel** button in `render_player_launcher` (`crates/atelier-app/src/main.rs`) when `is_joining_lobby()` is true, updating `render_role_header` tooltip and re-enabling controls immediately.
- [x] 1.3 Add unit tests in `crates/atelier-net/src/session.rs` and `crates/atelier-app/src/main.rs` covering in-flight join cancellation, stale-event suppression, and immediate UI control re-enabling.
- [x] 1.4 Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`, then sync specs and archive the OpenSpec change.
