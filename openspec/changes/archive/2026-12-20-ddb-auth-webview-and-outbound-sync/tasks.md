# Tasks

## 1. Feature Flags, Dependencies, CI, and Vault Status

- [x] 1.1 Add `keyring` (optional under `ddb-auth` default feature) in `Cargo.toml` and `crates/atelier-net/Cargo.toml`, add `wry`, `tao`, and macOS `objc2*` popup-delegate deps (optional under `ddb-webview` default feature implying `ddb-auth`) in `crates/atelier-app/Cargo.toml`, add `libwebkit2gtk-4.1-dev` to `.github/workflows/ci.yml`, and promote `wry`, `tao`, macOS `objc2*`, and `keyring` to `decided` in `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md`; verify `cargo check --workspace` and `cargo check --workspace --no-default-features` both succeed.

## 2. Auth Credential Store and Authenticated REST Client (`atelier-net`)

- [x] 2.1 Create `crates/atelier-net/src/ddb_auth.rs` with `CredentialStore` (`KeyringCredentialStore` + `MemoryCredentialStore`), std-only base64url JWT claim decoder, secret-redacting error helper, and `DdbAuthManager` (`cobalt-token` exchange with `Origin`/`Referer` fallback on `400`/`403`, in-memory JWT cache, 30 s pre-expiry refresh, single `401` refresh retry, `sign_out`); verify with mock HTTP tests covering exchange, claim parsing, pre-expiry refresh, `401` retry, sign-out, and zero secret leakage in errors.
- [x] 2.2 Extend `crates/atelier-net/src/dndbeyond.rs` with Bearer-authenticated `fetch_dndbeyond_character_with_auth` (leaving `fetch_public_dndbeyond_character` header-free), `fetch_active_campaigns`, `fetch_scds_characters`, and all six `character-service/v5` `PUT` methods (`/life/hp/damage-taken`, `/life/death-saves`, `/spell/slots`, `/spell/pact-magic`, `/action/limited-use`, `/inventory/currency`); verify with mock HTTP tests checking exact paths, headers, and JSON payloads plus `401`/`403`/`429` mapping.

## 3. Debounced Serialized Outbound Sync Worker (`atelier-net`)

- [x] 3.1 Create `crates/atelier-net/src/ddb_sync.rs` implementing `DdbSyncSnapshot::from_sheet_json`, `DdbDirtyFields` diffing (including temp-HP-only resets), `record_inbound_snapshot` echo suppression, and `DdbOutboundSyncWorker` (350 ms debounce, dirty coalescing, single-flight serialized `PUT` queue, `429`/5xx exponential backoff, `AuthRequired`/`Forbidden`/`OfflinePending`/`Synced` status updates, immediate `SyncNow` flush); verify with unit and mock HTTP tests covering coalescing, ordering, temp-HP-only sync, echo suppression, backoff, and `401`/`403` handling.

## 4. Native WebView Sign-In Subprocess (`atelier-app`)

- [x] 4.1 Create `crates/atelier-app/src/ddb_webview.rs` and dispatch `--ddb-login --profile <id>` at the top of `main()` before `eframe::run_native` (strictly validating `<id>`), using `tao`/`wry` with Phase 0 macOS `WKUIDelegate::webViewDidClose:` popup closure, `webview.cookies()` `dndbeyond.com` suffix capture, delayed post-popup cookie checks, direct `KeyringCredentialStore` write, `clear_all_browsing_data()`, and stdout limited strictly to `ok`, `cancelled`, or sanitized `error: ...`; verify with unit tests for profile ID validation, cookie domain matching, load-trigger logic, and stdout sanitization plus compiling cleanly with default and `--no-default-features`.

## 5. App Integration, Ownership Rules, and UI (`atelier-app`)

- [x] 5.1 Wire D&D Beyond account controls into the profile modal and D&D Beyond import modal in `crates/atelier-app/src/main.rs` (async subprocess **Sign in with D&D Beyond**, **Sign out**, macOS passkey hint, hidden collapsible **Advanced: Paste Session Cookie** fallback, profile-removal keychain cleanup, and authenticated private URL/ID fetch fallback to zero-auth public fetch); verify with headless UI/app tests covering signed-out zero-auth mode, cookie-paste fallback with `MemoryCredentialStore`, passkey hint display, profile isolation/removal, and non-persistence in `user_profiles.json` and `character_vault.json`.
- [x] 5.2 Wire per-character `Sync to D&D Beyond` (`sync_outbound`) toggle, status pill (`DDB synced`, `DDB syncing`, `DDB offline / pending`, `DDB re-auth needed` with one-click re-auth, `DDB read-only / 403`, **Sync now**), and owner-only sync triggers in `crates/atelier-app/src/main.rs` (local edits, rests, vault edits, and remote-player handling of incoming `ServerBroadcast::ActorUpserted`); verify with headless UI/app tests confirming owner-only enqueueing, unowned actor suppression, status pill rendering, and zero credentials in serialized stores or `iroh` messages.

## 6. Workspace Verification

- [x] 6.1 Run `cargo test --workspace` (with `atelier-net` sequential `--test-threads=1` if parallel UDP contention occurs), `cargo check --workspace --no-default-features`, and `cargo build --workspace`, confirming zero errors and zero compiler warnings.

## Workflow follow-up

- Optionally run one live manual smoke check of **Sign in with D&D Beyond**, private character fetch, and `PUT /action/limited-use` on an owned character before release.
- Sync delta specs to `openspec/specs/` and archive `ddb-auth-webview-and-outbound-sync` after implementation and review pass (`openspec-archive-change`).
- Commit, push `feat/ddb-phase3-auth-webview-outbound-sync`, and open a pull request onto `main`.
