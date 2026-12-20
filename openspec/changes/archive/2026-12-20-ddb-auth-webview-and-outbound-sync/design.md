# Design

## Context

See `proposal.md` for motivation. Phase 0 verified macOS ARM behavior via an isolated spike (`DEC-014`); Phases 1 and 2 are merged on `main` (`22b3f01`), giving us `DndBeyondSource` on `LocalCharacter`, `spell_slot_1..9_used/max`, `pact_slot_level/used/max`, `apply_dnd5e_rest`, and `SheetAction.external_ref` (`id`, `entity_type_id`). Existing crates:
- `crates/atelier-core` (no new dependencies)
- `crates/atelier-net` (`reqwest 0.13` with `rustls`, `tokio 1`, `serde`, `serde_json`, `thiserror`)
- `crates/atelier-app` (`eframe 0.34`, `atelier-core`, `atelier-net`; single binary entrypoint in `src/main.rs`)

## Goals / Non-Goals

**Goals:**
- Isolate all authenticated D&D Beyond logic and native WebView dependencies behind feature flags (`ddb-auth`, `ddb-webview`).
- Keep WebView RAM at 0 MB during normal VTT play by executing sign-in inside a short-lived subprocess before `eframe::run_native`.
- Guarantee zero credential persistence outside the OS keychain and zero secret leakage into errors, logs, stdout, CLI arguments, SQLite, JSON stores, or `iroh` frames.
- Implement clean-room Rust outbound sync that avoids `avrae`'s known sync bugs (no unserialized out-of-order `PUT`s, no skipped temp-HP-only resets, no inbound echo-back, no wrong-owner token usage).

**Non-Goals:**
- No speculative D&D Beyond character-list picker (`character/v5/character/list` returned `400` and `api/character/v5/list` returned `404` in Phase 0).
- No campaign linking UI or outbound Game Log posting (Phase 4).
- No inbound Game Log WebSocket or polling loop (`tokio-tungstenite` stays `proposed` for Phase 5).
- No SQLite `SCHEMA_VERSION` bump and no P2P protocol changes.

## Decisions

1. **Cargo feature flags and dependencies**
   - `atelier-net`: `ddb-auth = ["dep:keyring"]` (default enabled). Dependency `keyring = { version = "3", features = ["apple-native", "windows-native", "sync-secret-service", "crypto-rust"], optional = true }`.
   - `atelier-app`: `ddb-auth = ["atelier-net/ddb-auth"]`, `ddb-webview = ["ddb-auth", "dep:tao", "dep:wry", ...macos objc2 deps...]` (both default enabled). Workspace pins: `wry = "0.57"`, `tao = "0.34"`, and macOS-only minimal `objc2 = "0.6"`, `objc2-app-kit = "0.3"`, `objc2-foundation = "0.3"`, `objc2-web-kit = "0.3"` features matching the Phase 0 spike.
   - Implement base64url JWT payload decoding with ~40 lines of standard-library Rust instead of adding a `base64` crate.
   - Add `libwebkit2gtk-4.1-dev` to `.github/workflows/ci.yml` for Linux builds with default features.
   - Building with `--no-default-features` strips `keyring`, `wry`, `tao`, and macOS `objc2*` cleanly while keeping zero-auth public URL and `.json` import operational.
   - Alternative rejected: always-on WebView dependencies (increases Linux build friction and prevents cleanly disabling authenticated access if Terms of Service change).

2. **On-demand sign-in WebView subprocess (`crates/atelier-app/src/ddb_webview.rs`)**
   - Early in `main()` before `eframe::run_native`, check for `--ddb-login --profile <id>`. Validate `<id>` strictly (non-empty ASCII alphanumeric, `_`, or `-`, max 128 chars, covering UUID hex IDs and `GM_VAULT_PROFILE_ID = "__gm__"`).
   - Launch a visible `tao` window hosting `wry::WebView` at `https://www.dndbeyond.com/sign-in` using the exact Phase 0 verified macOS configuration:
     - `NewWindowResponse::Create` backed by a custom macOS `WKUIDelegate::webViewDidClose:` + `NSWindowDelegate` popup handler (with `setReleasedWhenClosed(false)` and `Drop` clearing delegates) so OAuth popups close automatically.
     - Capture `CobaltSession` via `webview.cookies()` (never `cookies_for_url`, which misses `domain="dndbeyond.com"` on macOS `wry 0.57`) with `dndbeyond.com` / `*.dndbeyond.com` suffix matching and delayed checks (1.5 s and 4.0 s after popup close for the SPA token exchange).
   - Write `CobaltSession` directly into `KeyringCredentialStore` under the requested profile ID, call `clear_all_browsing_data()`, tear down popups/window, and print strictly one status line on stdout: `ok`, `cancelled`, or `error: <sanitized message>`. Exit `0` on `ok` / `cancelled`, `1` on error.
   - Alternative rejected: running `tao`/`wry` inside the `eframe` process (Cocoa/GTK/winit main-thread event-loop conflicts and lingering WebView memory during play).

3. **Credential store and in-memory JWT manager (`crates/atelier-net/src/ddb_auth.rs`)**
   - Service name: `"rpg-atelier-dndbeyond"`; account key: validated `profile_id` (`__gm__` for GM vault).
   - Trait `CredentialStore: Send + Sync` with `get_cobalt_session`, `set_cobalt_session`, `delete_cobalt_session`, implemented by `KeyringCredentialStore` and `MemoryCredentialStore` (for tests without touching OS keychain).
   - `DdbAuthManager`:
     - Holds `Arc<dyn CredentialStore>`, `reqwest::Client` (`rustls`, `redirect::Policy::none()`, 15 s timeout), and `tokio::sync::Mutex<Option<CachedToken>>` in memory only.
     - `exchange_cobalt_token` posts to `https://auth-service.dndbeyond.com/v1/cobalt-token` with bare `Cookie: CobaltSession=...` and `Content-Length: 0` (retrying once with `Origin`/`Referer` if `400`/`403`, matching Phase 0).
     - Decodes JWT claims (`exp`, `nbf`, `iat`, `nameidentifier`, `name`, `displayName`, `role`) without verifying the third-party signature (transport TLS authenticates DDB). Treats tokens as expired 30 seconds before expiry (`TOKEN_REFRESH_MARGIN`).
     - Exposes `bearer_token(&self, profile_id)` and `force_refresh(&self, profile_id)` (for single `401` retry), plus `sign_out(&self, profile_id)` clearing both in-memory cache and keychain entry.
     - Sanitizes all error strings with a helper that replaces any occurrence of the active cookie or JWT value with `[REDACTED]`.

4. **Authenticated REST clients (`crates/atelier-net/src/dndbeyond.rs`)**
   - Add `fetch_dndbeyond_character_with_auth(input, auth, profile_id)` reusing URL normalization and body limits, attaching `Authorization: Bearer <token>` when signed in and retrying once on `401` after `force_refresh`. Keep `fetch_public_dndbeyond_character` completely header-free.
   - Add `fetch_active_campaigns(auth, profile_id)` (`GET https://www.dndbeyond.com/api/campaign/stt/active-campaigns`) returning `Vec<DdbCampaignSummary>`.
   - Add `fetch_scds_characters(auth, profile_id, &[u64])` (`POST https://character-service-scds.dndbeyond.com/v2/characters`) returning found/queued/not-found records for diagnostics and future phases.
   - Add the six Bearer-only `PUT` methods against `https://character-service.dndbeyond.com/character/v5`:
     - `put_hp`: `/life/hp/damage-taken` (`removedHitPoints`, `temporaryHitPoints`, `characterId`)
     - `put_death_saves`: `/life/death-saves` (`successCount`, `failCount`, `characterId`)
     - `put_spell_slots`: `/spell/slots` (`level1..level9`, `characterId` — **used** counts)
     - `put_pact_magic`: `/spell/pact-magic` (`level1..level5`, `characterId` — **used** counts)
     - `put_limited_use`: `/action/limited-use` (`id`, `entityTypeId`, `uses`, `characterId` — **used** count `uses_max - uses_remaining`)
     - `put_currency`: `/inventory/currency` (`cp`, `sp`, `ep`, `gp`, `pp`, `characterId`)

5. **Debounced, serialized outbound sync worker (`crates/atelier-net/src/ddb_sync.rs`)**
   - `DdbSyncSnapshot::from_sheet_json(character_id, sheet_json)` captures `removed_hp` (`(max_hp - hp).max(0)`), `temp_hp`, `death_save_successes`, `death_save_failures`, `spell_slots_used: [i64; 9]`, `pact_slots_used: [i64; 5]`, `limited_uses: BTreeMap<(i64, i64), i64>` (keyed by `ExternalActionRef` `(id, entity_type_id)` -> `used`), and `currency: (cp, sp, ep, gp, pp)`.
   - `DdbSyncSnapshot::diff(&prev, &next) -> DdbDirtyFields` compares every field explicitly — including `temp_hp` when `removed_hp` did not change (fixing `avrae` bug #4).
   - `DdbOutboundSyncWorker` runs a single Tokio task per active sync session on a dedicated background runtime thread (matching existing `atelier-net` async task spawning pattern):
     - Coalesces incoming `UpdateSnapshot` commands over a 350 ms debounce window before flushing dirty fields.
     - Executes `PUT`s sequentially in deterministic order (HP, death saves, spell slots, pact magic, limited uses, currency) with no concurrent writes for the same character (fixing `avrae` bug #2).
     - `record_inbound_snapshot(character_id, snapshot)` updates the baseline snapshot without enqueueing any dirty flags (fixing `avrae` bug #3).
     - Status enum emitted to the UI channel: `Idle`, `Syncing`, `Synced { at_unix }`, `OfflinePending { pending_count, retry_in_secs, detail }`, `AuthRequired { detail }`, `Forbidden { detail }`.
     - Retry policy: exponential backoff (`2 s`, `4 s`, `8 s`, capped `60 s`) on network errors, `429`, and `5xx`; halt retries on `401` (`AuthRequired`) or `403` (`Forbidden`). Manual `SyncNow` flushes immediately without waiting for the debounce timer.

6. **App ownership and UI wiring (`crates/atelier-app/src/main.rs`)**
   - **Account state**: Track signed-in status per `active_vault_profile_id()` (including `GM_VAULT_PROFILE_ID`) via keychain presence and cached metadata (`display_name`, never raw cookies or JWTs). When a profile is removed, call `sign_out(&profile_id)` to clear its keychain entry.
   - **Sign-in / fallback UX**:
     - Profile modal & D&D Beyond import modal show **Sign in with D&D Beyond** (spawns `std::env::current_exe()` with `--ddb-login --profile <id>` on a background thread and polls exit status without blocking `egui`), **Sign out**, a one-line macOS hint noting `WKWebView` does not support third-party passkeys, and a collapsed `CollapsingHeader` **Advanced: Paste Session Cookie** (password-masked `TextEdit`, never logged or persisted outside the keychain).
     - When signed in, **Fetch Character** uses authenticated `fetch_dndbeyond_character_with_auth` so private URLs/IDs import seamlessly; when signed out, it continues calling zero-auth `fetch_public_dndbeyond_character`.
   - **Outbound sync UX & ownership rule**:
     - Show `Sync to D&D Beyond` toggle (`sync_outbound`) and status pill (`DDB synced`, `DDB syncing`, `DDB offline / pending`, `DDB re-auth needed` with one-click re-auth, `DDB read-only / 403`, and **Sync now**) on linked vault characters and owned campaign sheets.
     - Trigger outbound snapshot enqueueing strictly when the local peer owns the character (`is_gm_vault_context()` for GM-owned actors, or `actor.owner_peer_id == Some(local_peer_id)` for players) — including when a remote player receives GM-applied damage or healing via `ServerBroadcast::ActorUpserted`.

## Risks / Trade-offs

- [Google/third-party passkeys fail inside macOS `WKWebView`] -> Display a clear hint recommending password + device prompt or Wizards email, and keep the hidden cookie-paste fallback.
- [Linux requires `libwebkit2gtk-4.1-dev` for `ddb-webview`] -> Gate behind default-enabled `ddb-webview` feature flag so users can build with `--no-default-features`, and update `.github/workflows/ci.yml` for Linux CI.
- [DDB character-list API path was invalid in Phase 0 (`400`/`404`)] -> Ship authenticated URL/ID fetch now and defer an in-app character picker until a valid endpoint is confirmed.
- [`PUT /action/limited-use` was skipped in Phase 0 because the test character lacked a limited-use action] -> Implement per the wire contract verified in `avrae` and validate against mock HTTP servers now; flag for one live manual smoke check after apply.
- [Subprocess sign-in adds a second app invocation path] -> Validate `--profile` strictly and dispatch before `eframe::run_native` and before opening any SQLite stores, profiles, or networking endpoints.
