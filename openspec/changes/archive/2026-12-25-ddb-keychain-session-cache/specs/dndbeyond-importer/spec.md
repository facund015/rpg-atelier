# Spec Delta

## ADDED Requirements

### Requirement: Cache D&D Beyond keychain session state in memory to avoid repeated OS prompts
`DdbAuthManager` SHALL cache per-profile session presence, secret value, and keychain read errors in memory (serialized across concurrent readers), reading from the OS keychain at most once per profile per session until `save_session`, `sign_out`, WebView sign-in completion, or explicit retry invalidates it, while never persisting secrets to disk or logs.

#### Scenario: Repeated UI checks, concurrent readers, and JWT refreshes perform one keychain read
- **WHEN** UI frames repeatedly check saved session status, concurrent threads request tokens on cold launch, and short-term bearer JWTs expire and refresh for the same profile
- **THEN** the OS keychain is queried at most once for that profile and cached secrets never appear in `Debug` output, logs, or persisted files

#### Scenario: Keychain errors cache without prompt loops and WebView sign-in invalidates the cache
- **WHEN** an OS keychain read returns an error or denial, and later the user clicks `Retry Keychain` or finishes native WebView sign-in for that profile
- **THEN** subsequent UI frames do not re-query the keychain while the error is cached, `Retry Keychain` displays and clears the cached error to retry, and WebView sign-in invalidates the cache so the newly saved session loads cleanly
