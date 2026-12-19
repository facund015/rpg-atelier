# Design

## Context

See `proposal.md` for motivation and `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md` for the full architectural record. On macOS ARM, a standalone out-of-repo Phase 0 verification spike confirmed the feasibility of opt-in native WebView sign-in, short-term bearer JWT exchange, read-only character/SCDS/campaign endpoints, direct Game Log WebSocket and `postMessage` delivery with a custom `source`, and reversible Bearer-only `PUT` write-backs on owned characters.

## Goals / Non-Goals

**Goals:**
- Align living OpenSpec capability contracts (`desktop-shell` and `dndbeyond-importer`) with `DEC-014`, `DEC-003`, `DEC-013`, and `REQ-004`.
- Capture verified Phase 0 macOS ARM constraints so Phases 1 through 5 can reference them without repeating the spike.

**Non-Goals:**
- Adding dependencies to `Cargo.toml` or implementing any runtime sign-in, sync, or WebSocket code in this change.
- Changing project licensing (`MIT OR Apache-2.0` per `DEC-011`).

## Decisions

1. **Subprocess-isolated sign-in WebView (feature-gated `ddb-webview`)**:
   - Run the temporary native OS WebView (`wry` + `tao`, both `proposed`) in a dedicated subprocess mode (`rpg-atelier --ddb-login --profile <id>`) before `eframe::run_native`.
   - Keeps `winit`/Cocoa/GTK main-thread event loops isolated, ensures 0 MB WebView memory during play, and allows authenticated D&D Beyond code to be disabled cleanly if Terms of Service change (`DEC-005`).
   - Alternative rejected: full Tauri/Electron rewrite (unnecessary disruption to native `eframe` + `wgpu` VTT).

2. **OS keychain + in-memory short-term JWT exchange**:
   - Store `CobaltSession` only in the OS keychain (`keyring`, `proposed`, preferring `sync-secret-service` + `crypto-rust` on Linux).
   - Exchange `CobaltSession` via `POST https://auth-service.dndbeyond.com/v1/cobalt-token` (bare `Cookie: CobaltSession=...`, no `Origin` header required; `ttl=300`, JWT uses `nbf` and `exp`) and keep the JWT strictly in memory.
   - Peer owns its own credential and communicates directly with D&D Beyond only for actors it owns; the GM remains canonical SQLite authority (`DEC-009`).

3. **Custom Game Log `source` and echo suppression**:
   - Use `source="rpg-atelier"` (verified HTTP `200` on both `userId` and `gameId` scopes with live WebSocket receipt on `wss://game-log-api-live.dndbeyond.com/v1`).
   - Never spoof `"avrae"`. Pair source filtering with an `event.id` LRU cache and explicit inbound-update flags to prevent feedback loops.

4. **Phase 0 verified `wry 0.57.4` macOS quirks to handle in Phase 3**:
   - `NewWindowResponse::Allow` omits `WKUIDelegate::webViewDidClose:` on macOS; use `NewWindowResponse::Create` with a custom delegate so OAuth popups close automatically.
   - `cookies_for_url("https://www.dndbeyond.com/")` checks exact host equality and misses `domain="dndbeyond.com"`; call `webview.cookies()` once and match `dndbeyond.com` / `*.dndbeyond.com` suffixes.
   - The `WebContext` directory is ignored on macOS unless `data_store_identifier` is set, and `clear_all_browsing_data()` is asynchronous and fire-and-forget.

5. **Proposed crates (not yet added to `Cargo.toml`)**:
   - `wry` (`proposed`, `>= 0.47`; spike verified `0.57.4`)
   - `tao` (`proposed`; spike verified `0.34.8`)
   - `keyring` (`proposed`)
   - `tokio-tungstenite` (`proposed`; spike verified `0.28.0` with `rustls`)
   - Note: Linux CI (`.github/workflows/ci.yml`) already installs `libgtk-3-dev` and will need `libwebkit2gtk-4.1-dev` when `ddb-webview` is enabled in Phase 3.

## Risks / Trade-offs

- [macOS `WKWebView` blocks Google passkeys] -> Show a short hint in the sign-in dialog recommending password plus device prompt or Wizards email, and keep the hidden manual cookie fallback.
- [D&D Beyond character-list endpoint not yet verified (`character/v5/character/list` returned `400`; `www.dndbeyond.com/api/character/v5/list` returned `404`)] -> Phase 3 defaults to URL/ID input unless a valid list endpoint is confirmed later.
- [Undocumented upstream APIs or Terms of Service changes] -> Keep zero-auth public URL and `.json` import working, keep authenticated code isolated behind a Cargo feature flag, and never bypass CAPTCHA, WAF, or paywalls.
- [Platform gaps remaining] -> Verify Windows 11 (`WebView2`), Linux (`WebKitGTK`), Wizards email/password SSO, Apple SSO, and `PUT /action/limited-use` during Phase 3 implementation.
