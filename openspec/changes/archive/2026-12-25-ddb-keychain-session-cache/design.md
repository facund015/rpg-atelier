# Design

## Context

See `proposal.md` for motivation and issue #93. `DdbAuthManager` in `crates/atelier-net/src/ddb_auth.rs` currently caches only short-lived bearer JWTs in `cache: AsyncMutex<HashMap<String, DdbAuthToken>>` and hits `self.store.get_cobalt_session(profile_id)` on every `has_saved_session` call (executed every `egui` frame in `render_role_header`, `render_ddb_account_card`, `render_ddb_sync_bar`, and the D&D Beyond import modal) and on every 5-minute JWT refresh in `exchange_and_cache`. On macOS, `keyring`'s legacy Login Keychain displays an interactive password dialog until "Always Allow" is granted, and every uncached local `cargo build` changes the binary CDHash so macOS invalidates prior "Always Allow" ACLs.

## Goals / Non-Goals

**Goals:**
- Reduce OS Keychain reads per profile to at most one per app launch across UI frames, concurrent threads, and JWT refreshes.
- Prevent prompt loops after a user clicks Deny or cancels a Keychain dialog.
- Keep `CobaltSession` strictly inside the OS keychain and process memory per `DEC-014`.

**Non-Goals:**
- Storing credentials outside the OS keychain.
- Automating Apple Developer ID signing or notarization.

## Decisions

### 1. Per-profile `CachedCobaltSession` with serialized store I/O
Add to `DdbAuthManager`:
- `session_cache: StdMutex<HashMap<String, CachedCobaltSession>>`
- `store_io_lock: StdMutex<()>`

Where:
```rust
enum CachedCobaltSession {
    Present(String),
    Absent,
    Error(String),
}
```
Use double-checked locking inside `load_session_cached(profile_id)`:
1. Lock `session_cache` briefly; if entry exists, clone and return it immediately without touching `store`.
2. Acquire `store_io_lock` (never held across `.await`).
3. Re-check `session_cache` (so a second thread arriving during a blocking macOS dialog reuses the first thread's result instead of triggering a second dialog).
4. Call `self.store.get_cobalt_session(profile_id)`, redact any secret from errors, insert `Present(val)` / `Absent` / `Error(msg)` into `session_cache`, and return it.

Rationale: Prevents both per-frame prompt storms and cold-launch thundering-herd prompts when UI rendering and background sync/inbound threads check auth simultaneously. Alternative rejected: caching only `bool` presence in `user_profiles.json`, which would still re-read Keychain on every 5-minute JWT refresh and risk stale UI state when the Keychain entry is cleared externally.

### 2. Write-through, invalidation, and error recovery
- `save_session(profile_id, cobalt)`: write to `self.store`, then insert `CachedCobaltSession::Present(trimmed.to_string())` into `session_cache` and evict the cached JWT. Subsequent reads never re-query the Keychain.
- `sign_out(profile_id)`: delete from `self.store`, insert `CachedCobaltSession::Absent` into `session_cache`, and evict the cached JWT.
- `invalidate_cached_session(profile_id)`: remove the entry from `session_cache` so the next lookup re-reads `self.store`.
- `keychain_error(profile_id) -> Option<String>`: non-I/O read of `session_cache` returning `Some(msg)` only when the cached entry is `Error(msg)`.
- `has_saved_session(profile_id) -> bool`: delegates to `load_session_cached(profile_id)` and returns `matches!(..., Ok(Some(_)))`.
- `exchange_and_cache(profile_id, now)`: delegates to `load_session_cached(profile_id)` and maps `CachedCobaltSession::Error(msg)` to `DdbAuthError::Keyring(msg)`.
- `DdbAuthManager::fmt`: never prints `session_cache` contents so cached secrets never appear in `Debug` output.

### 3. WebView subprocess invalidation and `Retry Keychain` UI
Because `ddb_webview` writes the new `CobaltSession` from a separate helper subprocess, `poll_ddb_auth_and_sync` (`crates/atelier-app/src/main.rs`) must call `self.ddb_auth.invalidate_cached_session(&profile_id)` on `DdbLoginOutcome::SignedIn` before starting `start_ddb_verify_session`.

In `render_ddb_account_card`, read `self.ddb_auth.keychain_error(profile_id)`. When present, display the sanitized message with a compact `"Retry Keychain"` button that calls `self.ddb_auth.invalidate_cached_session(profile_id)` so the user can retry once after denying a prompt or unlocking the Keychain.

### 4. Local macOS dev signing documentation
Add a short macOS section to `README.md` explaining that legacy Login Keychain binds "Always Allow" to the binary's code-signature hash, which changes on every local `cargo build`, and providing the minimal `codesign --force --sign "<Local Cert Name>" target/debug/atelier-app` snippet.

## Risks / Trade-offs

- **External Keychain edits during an active session** → Users can recover via `"Retry Keychain"`, sign-in, or sign-out, or by restarting the app.
- **Holding `store_io_lock` while a user answers a macOS dialog** → Blocks only other Keychain reads for that single dialog, which is desired because macOS Keychain itself serializes modal prompts poorly; the lock is never held across `.await`.
