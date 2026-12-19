## MODIFIED Requirements

### Requirement: Fetch public D&D Beyond characters asynchronously without cookie scraping
The system SHALL normalize D&D Beyond character sheet URLs and numeric IDs to `https://character-service.dndbeyond.com/character/v5/character/{id}?includeCustomItems=true`, perform HTTP requests off the UI thread with bounded timeout and cancellation, and keep zero-auth public character fetching and local `.json` import working with no account sign-in required. The system SHALL NEVER scrape cookies from external browser profiles and SHALL NEVER persist session cookies or authentication tokens in `user_profiles.json`, `character_vault.json`, campaign SQLite databases, logs, CLI arguments, stdout, or P2P frames. As an opt-in exception per `DEC-014`, the system MAY perform user-initiated local D&D Beyond sign-in through a temporary, visible native OS WebView or an explicit user-provided session cookie fallback, storing the session cookie exclusively in the OS keychain scoped by local profile ID and exchanging it only in memory for short-term bearer tokens used directly by the owning peer.

#### Scenario: Normalizing a public character URL and canceling an in-flight fetch
- **WHEN** a user pastes either `https://www.dndbeyond.com/characters/12345678` or `12345678` and starts a fetch without signing in, then activates `Cancel` before completion
- **THEN** the client targets the canonical `character-service/v5` URL off the UI thread with no authentication headers, aborts cleanly on cancel, and ignores any late response

#### Scenario: Opt-in local sign-in keeps credentials isolated to the OS keychain and memory
- **WHEN** a user explicitly initiates D&D Beyond sign-in (or supplies a session cookie via the fallback input) for a local profile
- **THEN** the long-lived session cookie is written exclusively to the OS keychain keyed by profile ID, any short-term bearer token is held only in memory and refreshed before expiry, and no cookie or token appears in profile JSON, vault JSON, campaign SQLite, logs, CLI arguments, stdout, or P2P messages
