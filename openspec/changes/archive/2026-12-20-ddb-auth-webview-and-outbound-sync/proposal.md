# Proposal

## Why

With Phase 1 (persistent D&D Beyond source links, merge updates, and portraits) and Phase 2 (`"dnd5e"` spell/pact slots, rests, `external_ref`, and raw v5 parser parity) merged, the app still cannot authenticate locally, fetch private D&D Beyond sheets, or sync combat resource updates back to D&D Beyond during play. Phase 3 implements the opt-in local sign-in flow and debounced outbound sync approved in `DEC-014` so players can run sessions with zero browser tabs and zero browser extensions while preserving zero-auth public URL and local `.json` imports.

## What Changes

- **Feature-gated dependencies and CI**:
  - Add workspace dependencies `keyring`, `wry`, `tao`, and macOS `objc2` popup-delegate bindings behind default-enabled `ddb-auth` (`atelier-net`, `atelier-app`) and `ddb-webview` (`atelier-app`, implies `ddb-auth`) feature flags so authenticated code and WebView dependencies can be stripped cleanly with `--no-default-features`.
  - Add `libwebkit2gtk-4.1-dev` to Linux CI dependencies in `.github/workflows/ci.yml`.
  - Applying Phase 3 promotes `wry`, `tao`, macOS `objc2` popup bindings, and `keyring` from `proposed` to `decided` in `DEC-014` (leaving `tokio-tungstenite` as `proposed` for Phase 5).
- **Credential storage and in-memory token exchange (`crates/atelier-net/src/ddb_auth.rs`)**:
  - Introduce a `CredentialStore` trait with `KeyringCredentialStore` (OS keychain scoped by local profile ID or `GM_VAULT_PROFILE_ID`) and `MemoryCredentialStore` (tests).
  - Add a standard-library base64url JWT claim decoder (no new `base64` dependency) and `DdbAuthManager` that exchanges `CobaltSession` via `POST https://auth-service.dndbeyond.com/v1/cobalt-token`, caches the short-term JWT in memory only, refreshes it 30 seconds before expiry, retries once on `401`, redacts secrets from errors, and supports sign-out.
- **Authenticated REST clients (`crates/atelier-net/src/dndbeyond.rs`)**:
  - Extend v5 character fetching with optional `Authorization: Bearer` support for private sheets while leaving unauthenticated public fetching unchanged.
  - Add `fetch_active_campaigns`, `fetch_scds_characters`, and all six Bearer-only `character-service/v5` `PUT` write-backs (`/life/hp/damage-taken`, `/life/death-saves`, `/spell/slots`, `/spell/pact-magic`, `/action/limited-use`, `/inventory/currency`).
  - Phase 0 verified `character/v5/character/list` (`400`) and `api/character/v5/list` (`404`) are invalid, so Phase 3 uses authenticated URL/ID input rather than a speculative character-list picker.
- **Debounced outbound sync worker (`crates/atelier-net/src/ddb_sync.rs`)**:
  - Add `DdbSyncSnapshot`, `DdbDirtyFields`, and per-character `DdbOutboundSyncWorker` with a 350 ms debounce, dirty-field coalescing, single-flight serialized queue, temp-HP-only change detection, explicit inbound echo suppression, and `401`/`403`/`429`/5xx backoff and status reporting.
- **On-demand sign-in WebView subprocess (`crates/atelier-app/src/ddb_webview.rs`)**:
  - Dispatch `--ddb-login --profile <id>` before `eframe::run_native` to launch a short-lived visible `tao`/`wry` window (keeping WebView RAM at 0 MB during normal play).
  - Handle macOS OAuth popup closure via `WKUIDelegate::webViewDidClose:`, capture `CobaltSession` using `webview.cookies()` with `dndbeyond.com` suffix matching, write directly into the OS keychain, call `clear_all_browsing_data()`, and print only `ok`, `cancelled`, or sanitized `error: ...` on stdout.
- **Profile, vault, importer, and live-sheet UI (`crates/atelier-app/src/main.rs`)**:
  - Add sign-in/sign-out controls, a macOS `WKWebView` passkey hint, and a hidden collapsible **Advanced: Paste Session Cookie** fallback in the profile/vault/D&D Beyond modal.
  - Support authenticated private URL/ID fetches when signed in.
  - Add a per-character `Sync to D&D Beyond` opt-in toggle, status pill (`DDB synced`, `DDB syncing`, `DDB offline / pending`, `DDB re-auth needed` with one-click re-auth, **Sync now**), and owner-only sync triggers covering local edits, standalone vault edits, rests, and GM-applied updates arriving via `ServerBroadcast::ActorUpserted`.

## Capabilities

### New Capabilities

### Modified Capabilities
- `dndbeyond-importer`: Add opt-in native WebView subprocess sign-in and hidden cookie fallback, private authenticated fetches (`v5 GET`, `active-campaigns`, `SCDS v2`) with in-memory bearer refresh, and debounced owner-only outbound sync across all six `character-service/v5` `PUT` endpoints.
- `user-profiles`: Scope optional D&D Beyond keychain credentials per local profile (plus `GM_VAULT_PROFILE_ID`) with cleanup on sign-out or profile removal and zero secrets persisted in `user_profiles.json`.

## Impact

- **Manifests & CI**: `Cargo.toml`, `crates/atelier-net/Cargo.toml`, `crates/atelier-app/Cargo.toml`, `.github/workflows/ci.yml`.
- **Networking**: `crates/atelier-net/src/lib.rs`, `crates/atelier-net/src/dndbeyond.rs`, new `crates/atelier-net/src/ddb_auth.rs`, new `crates/atelier-net/src/ddb_sync.rs`.
- **Desktop App**: `crates/atelier-app/src/main.rs`, new `crates/atelier-app/src/ddb_webview.rs`.
- **Vault Docs**: `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md` (promote `wry`, `tao`, macOS `objc2` popup bindings, and `keyring` from `proposed` to `decided` during apply).
- **Compatibility**: Zero SQLite schema version bump, zero P2P protocol changes, zero credentials written to JSON, SQLite, logs, CLI arguments, stdout, or `iroh` frames.
