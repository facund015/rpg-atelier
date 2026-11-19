# Design: Cancel In-Flight Join P2P Session Attempt

## Architecture

1. **Task Cancellation & Generation Filtering (`crates/atelier-net/src/session.rs`)**
   - `NetBridge` retains `client_task: Option<tokio::task::JoinHandle<()>>` and `client_gen: u64`.
   - Internal channel messages carry `(Option<u64>, NetEvent)` via a lightweight `EventSink` wrapper so host events (`None`) always pass through and client events (`Some(gen)`) only pass `NetBridge::poll_events()` when `gen == self.client_gen`.
   - `run_client_with_preset` also selects on `ClientCommand::Disconnect` during endpoint bind, dial, stream open, and `Hello`/`Welcome` handshake so direct callers abort cleanly without emitting a spurious `Disconnected` error.
   - `NetBridge::leave_lobby()` increments `client_gen`, sends `ClientCommand::Disconnect`, and calls `handle.abort()` on `client_task`.

2. **Desktop Shell UI (`crates/atelier-app/src/main.rs`)**
   - `AtelierApp::cancel_join()` calls `self.net.leave_lobby()`, clears `self.pending_join_id`, and sets `self.status_message = String::from("Connection cancelled.")`.
   - `render_player_launcher` renders a `Cancel` danger button next to the disabled `"Connecting..."` button whenever `is_joining_lobby()` is true.
   - Clearing `pending_join_id` immediately re-enables `Join Lobby`, saved-lobby `Join`, and `Change Role`.
