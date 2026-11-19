# Change: Cancel In-Flight Join P2P Session Attempt (#24)

## Why

When a player starts joining a P2P session (`Join Lobby` or `Join` on a saved lobby) and the GM is offline, the Lobby ID is stale, or dialing stalls, the user is stuck on `"Connecting..."` with `Join Lobby`, saved-lobby `Join`, and `Change Role` disabled until the connection times out or fails.

## What Changes

- Track the active client connection `JoinHandle` and a client attempt generation counter in `NetBridge` (`crates/atelier-net/src/session.rs`), plus handle `ClientCommand::Disconnect` during the pre-session bind/connect/handshake phase of `run_client_with_preset`.
- Update `NetBridge::leave_lobby` to bump the client generation, send `ClientCommand::Disconnect`, and abort the active client task, while filtering out any stale client events in `NetBridge::poll_events`.
- Add `AtelierApp::cancel_join` and a **Cancel** button beside `"Connecting..."` in `render_player_launcher` (`crates/atelier-app/src/main.rs`) whenever `is_joining_lobby()` is true, clearing `pending_join_id`, setting `status_message` to `"Connection cancelled."`, and immediately re-enabling join and role-switch controls.

## Impact

- `crates/atelier-net/src/session.rs`
- `crates/atelier-app/src/main.rs`
- `openspec/specs/p2p-lobby/spec.md`
- `openspec/specs/desktop-shell/spec.md`
