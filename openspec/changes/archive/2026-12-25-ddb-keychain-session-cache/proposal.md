# Proposal

## Why

GitHub issue #93 reports excessive macOS Keychain password prompts until the user clicks "Always Allow". `DdbAuthManager::has_saved_session` in `crates/atelier-net/src/ddb_auth.rs` performs an uncached `keyring::Entry::get_password()` call every time it is invoked, immediate-mode UI render paths (`render_role_header`, `render_ddb_account_card`, `render_ddb_sync_bar`, and the D&D Beyond import modal in `crates/atelier-app/src/main.rs`) call it every frame, and `exchange_and_cache` re-reads the Keychain on every 5-minute JWT refresh.

## What Changes

- **In-memory per-profile Keychain session cache (`atelier-net`)**: Add a per-profile `CachedCobaltSession` cache (`Present(String)`, `Absent`, `Error(String)`) serialized by a dedicated store I/O lock inside `DdbAuthManager` so each profile reads from the OS Keychain at most once per app session across all UI frames, concurrent background threads, and JWT refreshes. Cache Keychain denials/errors so prompts do not loop.
- **Explicit cache maintenance methods (`atelier-net`)**: Write through on `save_session`, set `Absent` and evict cached JWT on `sign_out`, add `invalidate_cached_session` and non-I/O `keychain_error`, and route `exchange_and_cache` through the cached loader.
- **Subprocess invalidation and error recovery UI (`atelier-app`)**: Invalidate the cached session in `poll_ddb_auth_and_sync` when the native WebView sign-in subprocess reports `DdbLoginOutcome::SignedIn`, and display any cached Keychain error with a `"Retry Keychain"` button inside `render_ddb_account_card`.
- **macOS dev code-signing guidance (`README.md`)**: Document signing local macOS dev builds with a stable self-signed certificate so Login Keychain "Always Allow" ACLs survive `cargo build` rebuilds.

### Out of Scope

- Replacing `keyring` with a custom on-disk secret file.
- Changing the `DEC-014` OS-keychain-only persistence boundary.
- Implementing Apple Developer ID release bundling or notarization.

## Capabilities

### New Capabilities

### Modified Capabilities

- `dndbeyond-importer`: Cache D&D Beyond keychain session presence, secret value, and read errors in memory per profile to eliminate repeated OS prompts while supporting WebView invalidation and explicit retry.

## Impact

- `crates/atelier-net/src/ddb_auth.rs` — Per-profile `session_cache`, `store_io_lock`, `load_session_cached`, `invalidate_cached_session`, `keychain_error`, and unit tests.
- `crates/atelier-app/src/main.rs` — Subprocess sign-in invalidation in `poll_ddb_auth_and_sync`, `"Retry Keychain"` button in `render_ddb_account_card`, and headless UI test.
- `README.md` — Concise macOS local dev code-signing instructions.
- No schema changes, no new crates, and no secret persistence outside the OS keychain and process memory (`DEC-014`).
