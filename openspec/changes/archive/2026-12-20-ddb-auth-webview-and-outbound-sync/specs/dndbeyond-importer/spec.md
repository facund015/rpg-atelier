## ADDED Requirements

### Requirement: Sign in locally via on-demand native WebView subprocess or session-cookie fallback
When D&D Beyond authentication is enabled, the system SHALL offer opt-in sign-in through a temporary native OS WebView subprocess launched before the main GPU UI, plus a hidden session-cookie paste fallback. The helper SHALL store `CobaltSession` exclusively in the OS keychain, clear transient browsing data, emit only status keywords on stdout, and compile out cleanly when feature flags are disabled.

#### Scenario: Signing in and out with the native WebView subprocess
- **WHEN** a user starts D&D Beyond sign-in for the active profile and completes authentication (including any OAuth popup flow)
- **THEN** the helper subprocess captures `CobaltSession` for `dndbeyond.com`, saves it directly to the OS keychain scoped to that profile ID, closes popups and clears transient browsing data, prints only `ok`, and signing out deletes the keychain entry and clears cached tokens

#### Scenario: Using the hidden session-cookie fallback without leaking credentials
- **WHEN** a user expands the hidden cookie-paste fallback, enters a `CobaltSession` value, or views the macOS sign-in dialog
- **THEN** the dialog displays a macOS passkey hint, saves the pasted cookie directly into the OS keychain, never writes cookies or bearer tokens into JSON files, SQLite, logs, CLI arguments, stdout, or P2P frames, and refuses empty inputs cleanly

### Requirement: Fetch private D&D Beyond characters, active campaigns, and SCDS summaries with in-memory bearer tokens
When signed in, the client SHALL exchange `CobaltSession` for a short-term bearer JWT held only in memory, refresh it 30 seconds before expiry, and retry once after a `401`. It SHALL fetch private `character-service/v5` sheets, `active-campaigns`, and `SCDS v2` summaries using Bearer auth while keeping unauthenticated public URL and local `.json` imports working when signed out.

#### Scenario: Fetching a private character with automatic token refresh
- **WHEN** a signed-in user fetches a private D&D Beyond character URL or ID while the cached JWT is expiring or rejected with `401`
- **THEN** the client refreshes the in-memory JWT from the keychain session cookie, retries the request once with `Authorization: Bearer <token>`, returns the parsed character import draft, and redacts any secret from error messages

#### Scenario: Preserving zero-auth public imports while signed out
- **WHEN** no D&D Beyond session cookie is stored for the active profile and the user imports a public character URL/ID or local `.json` file
- **THEN** the importer sends no authentication headers and completes the public fetch or offline import identically to before

### Requirement: Synchronize owned character combat resources outbound to D&D Beyond
For linked characters owned by the local peer with `sync_outbound` enabled, the system SHALL coalesce dirty edits over a 350 ms debounce window and serialize `PUT` write-backs to `/life/hp/damage-taken`, `/life/death-saves`, `/spell/slots`, `/spell/pact-magic`, `/action/limited-use`, and `/inventory/currency`. It SHALL suppress echoes of inbound updates, include temp-HP-only changes, surface `offline / pending` and `re-auth needed` states, and never push unowned actors.

#### Scenario: Debouncing and serializing outbound updates across combat resources
- **WHEN** the owning peer rapidly changes HP, temp HP (including clearing temp HP to zero), death saves, spell or pact slots, limited-use counters, currency, or applies a rest on a character with `sync_outbound` enabled
- **THEN** the outbound sync worker coalesces changes within 350 ms, sends the exact matching Bearer-authenticated `PUT` payloads in order without concurrent overlap, and transitions the character status pill to `DDB synced`

#### Scenario: Handling echo suppression, ownership isolation, and auth or network failures
- **WHEN** an inbound snapshot update arrives, another peer edits an actor the local peer does not own, a `PUT` fails with `429`/5xx/network error, or a `PUT` returns `401` or `403`
- **THEN** inbound updates emit no echo `PUT`, unowned actors never trigger outbound calls, transient failures retry with backoff while showing `DDB offline / pending`, `401` transitions to `DDB re-auth needed` with one-click re-auth, and `403` surfaces a non-fatal permission status
