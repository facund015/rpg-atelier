# Spec Delta

## ADDED Requirements

### Requirement: Share and switch saved D&D Beyond accounts across GM and local player profiles
The system SHALL persist non-secret D&D Beyond account metadata, scope bindings, and migrated-scope tracking in `DATA_DIR/ddb_accounts.json` with atomic writes and corrupt-JSON recovery. Users SHALL share, switch, scope-disconnect, or globally remove accounts across GM and player profiles, migrating legacy `<= v0.3.0` keychain entries lazily and deduplicating accounts on verified JWT `user_id` match.

#### Scenario: Sharing one account across GM and player profiles and switching accounts
- **WHEN** a user signs in to Account A, binds it to both GM mode and profile `"Aria"`, signs in to Account B, and switches `"Aria"` to Account B
- **THEN** GM mode continues using Account A, `"Aria"` uses Account B immediately, ephemeral campaign/character/Game Log/sync caches clear for `"Aria"`, inbound sync reconfigures to Account B, and both profiles remain isolated to their own `CharacterVaultStore` ownership

#### Scenario: Disconnecting a scope vs. globally removing a saved account
- **WHEN** a user clicks `Disconnect` on `"Aria"` while both GM mode and `"Aria"` share Account A, and later clicks `Sign Out & Remove` on Account A in the Account Manager
- **THEN** `Disconnect` clears only `"Aria"`'s binding (leaving Account A signed in for GM mode), whereas `Sign Out & Remove` deletes Account A's OS keychain entry and unbinds GM mode and any other referencing scopes

#### Scenario: Lazy migration of legacy per-profile keychain sessions
- **WHEN** the application runs after upgrading with an existing OS keychain entry keyed by `"gm_vault"` or a local profile ID and no entry yet in `ddb_accounts.json`
- **THEN** accessing that scope (or opening the Main Menu Account Manager) registers a saved account reusing that legacy ID and binds the scope to it automatically with zero re-login and without writing secrets to disk

#### Scenario: Deduplicating re-signed-in accounts by verified user_id
- **WHEN** a user adds a new D&D Beyond account whose verified JWT `user_id` matches an already saved account labeled `"Main Table"`
- **THEN** the newly verified entry keeps the `"Main Table"` label (if unnamed), all bindings referencing the old account repoint to the new account ID, the old metadata record is removed, and the superseded OS keychain entry is deleted

## MODIFIED Requirements

### Requirement: Sign in locally via on-demand native WebView subprocess or session-cookie fallback
When D&D Beyond auth is enabled, the system SHALL offer opt-in sign-in via a temporary native WebView subprocess plus a hidden cookie-paste fallback. It SHALL store `CobaltSession` only in the OS keychain keyed by account ID (`ddb_<hex>` or existing ID), clear transient data, print only status keywords, and compile out cleanly when disabled.

#### Scenario: Signing in and out with the native WebView subprocess
- **WHEN** a user starts D&D Beyond sign-in for a new or existing saved account and completes authentication (including any OAuth popup flow)
- **THEN** the helper subprocess captures `CobaltSession` for `dndbeyond.com`, saves it directly to the OS keychain keyed by that account ID, closes popups and clears transient browsing data, prints only `ok`, and global sign-out deletes the keychain entry and clears cached tokens

#### Scenario: Using the hidden session-cookie fallback without leaking credentials
- **WHEN** a user expands the hidden cookie-paste fallback, enters a `CobaltSession` value, or views the macOS sign-in dialog
- **THEN** the dialog displays a macOS passkey hint, saves the pasted cookie directly into the OS keychain under the target account ID, never writes cookies or bearer tokens into JSON files, SQLite, logs, CLI arguments, stdout, or P2P frames, and refuses empty inputs cleanly

### Requirement: Cache D&D Beyond keychain session state in memory to avoid repeated OS prompts
`DdbAuthManager` SHALL cache per-account session presence, secret value, and keychain read errors in memory (serialized across concurrent readers), reading from the OS keychain at most once per credential key per session until `save_session`, `sign_out`, WebView sign-in completion, or explicit retry invalidates it, while never scanning all local profiles eagerly on startup or idle Main Menu frames and never persisting secrets to disk or logs.

#### Scenario: Repeated UI checks, concurrent readers, and JWT refreshes perform one keychain read
- **WHEN** UI frames repeatedly check saved session status, concurrent threads request tokens on cold launch, and short-term bearer JWTs expire and refresh for the same account ID
- **THEN** the OS keychain is queried at most once for that account ID and cached secrets never appear in `Debug` output, logs, or persisted files

#### Scenario: Keychain errors cache without prompt loops and WebView sign-in invalidates the cache
- **WHEN** an OS keychain read returns an error or denial, and later the user clicks `Retry Keychain` or finishes native WebView sign-in for that account ID
- **THEN** subsequent UI frames do not re-query the keychain while the error is cached, `Retry Keychain` displays and clears the cached error to retry, and WebView sign-in invalidates the cache so the newly saved session loads cleanly
