---
id: DEC-014
type: decision
status: decided
crate_status: decided
tags:
  - decision
  - dndbeyond
  - auth
  - rendering
  - sync
  - security
  - legal
related:
  - "[[_Decisions-MOC]]"
  - "[[DEC-001 Target Platforms]]"
  - "[[DEC-003 Rendering Strategy]]"
  - "[[DEC-004 Hosting and Networking]]"
  - "[[DEC-005 Distribution and Monetization]]"
  - "[[DEC-007 Feature Specification Workflow]]"
  - "[[DEC-009 State Authority and Offline Drafts]]"
  - "[[DEC-011 Open-Source License]]"
  - "[[DEC-013 External Compendium Packs and Offline Character Import]]"
  - "[[REQ-004 Zero WebView Native GPU Rendering]]"
  - "[[REQ-005 Zero Cloud Campaign Storage]]"
---

# DEC-014: Authenticated D&D Beyond Integration and Sign-In WebView

## Choice
- **License (`AGPL-3.0-or-later`, [[DEC-011 Open-Source License]])**: Keep clean-room Rust implementation across every external integration component; do not copy or line-translate code or regexes from `avrae`. Capabilities missing from `avrae`'s open-source repository live in private cloud backends. (Updated from `MIT OR Apache-2.0` prior to public release.)
- **Scoped exception to [[DEC-003 Rendering Strategy]] and [[REQ-004 Zero WebView Native GPU Rendering]] (sign-in only)**:
  - Keep `eframe` (`egui` + `wgpu`) for the entire desktop application (Launcher, battlemap canvas, HUD, drawers, and character sheets).
  - Permit a temporary, on-demand native OS WebView (`WKWebView` on macOS ARM, `WebView2` on Windows 11, and `WebKitGTK` on Linux) **strictly for third-party sign-in**.
  - Launch the WebView as a short-lived subprocess of the same binary (for example, `rpg-atelier --ddb-login --profile <id>`) before `eframe::run_native` to avoid main-thread event-loop conflicts and keep WebView memory at 0 MB during normal play.
  - Gate authenticated D&D Beyond sign-in and sync behind dedicated module boundaries and a Cargo feature flag (for example, `ddb-webview`) so the capability can be disabled or stripped cleanly before public release ([[DEC-005 Distribution and Monetization]]) if Terms of Service change.
- **Opt-in local sign-in amending [[DEC-013 External Compendium Packs and Offline Character Import]]**:
  - Permit opt-in, user-initiated D&D Beyond sign-in in which the user authenticates directly inside the visible WebView window and completes any 2FA or CAPTCHA personally. Never bypass CAPTCHA, WAF, or paywalls.
  - After sign-in completes, the helper reads the `HttpOnly` `CobaltSession` cookie through the native WebView cookie-store API, saves it in the OS keychain keyed by saved D&D Beyond account ID (`ddb_<hex>` or legacy migrated scope ID, mapped to GM and local player profiles in non-secret `DATA_DIR/ddb_accounts.json`), clears transient browsing data, and prints only a status keyword (`ok`, `cancelled`, or an error message) on stdout—never the cookie or token.
- **Security and authority invariants ([[DEC-004 Hosting and Networking]], [[DEC-009 State Authority and Offline Drafts]], [[REQ-005 Zero Cloud Campaign Storage]])**:
  - Never persist `CobaltSession` or bearer tokens in `user_profiles.json`, `character_vault.json`, campaign SQLite, logs, CLI arguments, stdout, or `iroh` frames.
  - Exchange `CobaltSession` for a short-term bearer JWT via `POST https://auth-service.dndbeyond.com/v1/cobalt-token`, caching the JWT in memory only and refreshing it before expiry using `ttl` / `exp - nbf`.
  - Each peer talks to D&D Beyond directly using its own local keychain credential and only for actors it owns. The GM remains the canonical authority over campaign SQLite.
  - Tag outbound Game Log events with the custom source identifier `rpg-atelier` (never spoof `avrae`). Suppress outbound and inbound echoes using `source`, an `event.id` LRU cache, and explicit inbound-update flags.
- **Fallbacks preserved**:
  - Keep zero-auth public URL/ID and local `.json` import unchanged.
  - Provide a convenience action to open a character's `character-service/v5` JSON URL in the user's default browser for manual `.json` export.
  - Provide a hidden "Advanced: paste session cookie" fallback for environments lacking `WebKitGTK` or blocked SSO flows.
  - Display a brief hint in the sign-in dialog noting that macOS `WKWebView` does not support third-party passkeys, so users should sign in with a password and device prompt or Wizards email.
- **Crates locked (`decided`)**:
  - `wry` (`decided`, `0.57`) and `tao` (`decided`, `0.34`), plus minimal macOS `objc2` popup-delegate bindings (`decided`, `objc2` `0.6`, `objc2-app-kit`/`objc2-foundation`/`objc2-web-kit` `0.3`) so OAuth popups close on `webViewDidClose:`.
  - `keyring` (`decided`, `3`, with `apple-native`, `windows-native`, `sync-secret-service`, and `crypto-rust`).
  - `tokio-tungstenite` (`decided`, `0.28` with `rustls-tls-webpki-roots`), `futures-util` (`decided`, `0.3`, `sink`), and explicit `ring`-backed `rustls` (`0.23`), gated behind `atelier-net/ddb-auth`.
  - Linux CI (`.github/workflows/ci.yml`) installs `libwebkit2gtk-4.1-dev` for default `ddb-webview` builds.

## Phase 0 Verification Summary (macOS ARM, 2026-12-19)
Results from an isolated out-of-repo spike binary (no personal IDs, cookies, or tokens recorded):
- **Verified — Native WebView sign-in and cookie capture**: `wry 0.57.4` and `tao 0.34.8` completed Google SSO (password plus device prompt) in `WKWebView`. Popups closed automatically via `NewWindowResponse::Create` paired with a custom macOS `WKUIDelegate::webViewDidClose:` handler. The `/sign-in` page loaded in roughly 1.2–3.3 seconds. Calling `webview.cookies()` took 2–5 ms and captured `CobaltSession` (`HttpOnly`, `Secure`, `domain="dndbeyond.com"`) roughly 1.5 seconds after popup close during the SPA token exchange. Neither `cf_clearance` nor any `cf-mitigated` response header appeared.
- **Verified — Short-term token exchange**: `POST https://auth-service.dndbeyond.com/v1/cobalt-token` returned HTTP `200` with bare `Cookie: CobaltSession=...` and no `Origin` header required (`ttl=300`). The returned JWT uses `nbf` and `exp` (no `iat`), includes WS-Federation `nameidentifier`, `name`, `role`, and `displayName` claims, and omits `subscriber` and `subscriptiontier`.
- **Verified — Read-only Bearer REST endpoints**: With bare `Authorization: Bearer <token>` and no `Origin` header, `GET https://www.dndbeyond.com/api/campaign/stt/active-campaigns` returned `200`, private `GET https://character-service.dndbeyond.com/character/v5/character/{id}?includeCustomItems=true` returned `403` unauthenticated vs `200` with Bearer (`decorations.avatarUrl` host `www.dndbeyond.com`), and `POST https://character-service-scds.dndbeyond.com/v2/characters` returned `200`.
- **Verified — Account character-list endpoint (Issue #83, 2026-12-21)**: With bare `Authorization: Bearer <token>`, `GET https://character-service.dndbeyond.com/character/v5/characters/list?userId={userId}` (plural `characters`) returned Kestrel HTTP `200` with no `cf-mitigated` header, `success=true`, `pagination: {skip, take, total}`, and `data.characters[]` (`id`, `name`, `level`, `raceName`, `classDescription`, `characterSecondaryInfo`, `campaignId`, `campaignName`, `avatarUrl`, `isReady`, `status`, `statusSlug`). Earlier `400` responses were from the singular `character/list` path.
- **Verified — Game Log WebSocket and `postMessage`**: `wss://game-log-api-live.dndbeyond.com/v1` upgraded cleanly (`101`), and `POST https://game-log-rest-live.dndbeyond.com/v1/postMessage` returned `200` using custom `source="rpg-atelier"` for both `userId` and `gameId` scopes. A self-scoped non-persistent `dice/roll/fulfilled` event posted while the socket was open was received live on the WebSocket, confirming echo suppression is required.
- **Verified — Reversible Bearer-only `PUT` write-backs**: On an owned character, `PUT` returned `200` with `success=true` for `/life/hp/damage-taken` (including `+1` temporary hit points and restore), `/life/death-saves`, `/spell/slots`, `/spell/pact-magic`, and `/inventory/currency`. A non-owned or unpermitted character returned `403`.
- **Known `wry 0.57.4` macOS quirks**: `NewWindowResponse::Allow` omits `WKUIDelegate::webViewDidClose:` (use `NewWindowResponse::Create` with a delegate). `cookies_for_url("https://www.dndbeyond.com/")` checks exact host equality and misses `domain="dndbeyond.com"` (use `webview.cookies()` with `dndbeyond.com` / `*.dndbeyond.com` suffix matching). The `WebContext` directory is ignored on macOS unless `data_store_identifier` is set. `clear_all_browsing_data()` is asynchronous and fire-and-forget.
- **Known limitation — macOS passkeys**: Google passkeys fail inside macOS `WKWebView` without Apple browser entitlements and Associated Domains. `ASWebAuthenticationSession` supports passkeys, but cannot expose D&D Beyond session cookies without a registered OAuth callback.
- **Not yet verified (deferred to implementation phases)**: `PUT /action/limited-use` (test character had no limited-use action); optional extra write endpoints (inspiration, conditions, exhaustion, hit dice); Wizards email/password and Apple SSO; Windows 11 (`WebView2`) and Linux (`WebKitGTK`).

## Rationale
- Keeping `eframe` + `wgpu` for the VTT while isolating third-party sign-in inside a short-lived native OS WebView subprocess delivers zero browser tabs and zero browser extensions during active play with minimal architectural disruption.
- Storing only the user's `CobaltSession` in the OS keychain and exchanging it in memory for short-term bearer JWTs keeps campaign storage, profiles, logs, and P2P traffic free of credentials.
- Using clean-room Rust under [[DEC-011 Open-Source License]] (`AGPL-3.0-or-later`, updated from `MIT OR Apache-2.0` prior to public release) matches every D&D Beyond integration workflow accessible outside first-party private backends.

## Rejected
- **Browser extension companion**: Rejected because it forces a specific browser and an open tab during play, defeating the zero-tab goal.
- **Full rewrite to Tauri or Electron**: Rejected because the entire VTT UI and battlemap canvas already run natively on `eframe` + `wgpu`.
- **Re-licensing to GPLv3**: Rejected because missing `avrae` capabilities live in private cloud backends, so switching licenses unlocks zero extra D&D Beyond features.
- **Spoofing `source: "avrae"`**: Rejected to avoid echo-suppression collisions with Avrae and unnecessary Terms of Service risk.
- **Background cookie scraping from external browser profiles**: Rejected as fragile, intrusive, and unsafe.
- **Bypassing CAPTCHA, WAF, or paywalls**: Rejected permanently.
