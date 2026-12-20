## MODIFIED Requirements

### Requirement: Fetch public D&D Beyond characters asynchronously without cookie scraping
The system SHALL normalize D&D Beyond character sheet URLs (including `ddb.ac/characters/<id>`, `www.ddb.ac/characters/<id>`, and `sheet-pdfs/..._<id>.pdf` links) and numeric IDs to `https://character-service.dndbeyond.com/character/v5/character/{id}?includeCustomItems=true`, perform HTTP requests off the UI thread with bounded timeout and cancellation, and keep zero-auth public character fetching and local `.json` import working with no account sign-in required. The system SHALL NEVER scrape cookies from external browser profiles and SHALL NEVER persist session cookies or authentication tokens in `user_profiles.json`, `character_vault.json`, campaign SQLite databases, logs, CLI arguments, stdout, or P2P frames. As an opt-in exception per `DEC-014`, the system MAY perform user-initiated local D&D Beyond sign-in through a temporary, visible native OS WebView or an explicit user-provided session cookie fallback, storing the session cookie exclusively in the OS keychain scoped by local profile ID and exchanging it only in memory for short-term bearer tokens used directly by the owning peer.

#### Scenario: Normalizing a public character URL and canceling an in-flight fetch
- **WHEN** a user pastes either `https://www.dndbeyond.com/characters/12345678` or `12345678` and starts a fetch without signing in, then activates `Cancel` before completion
- **THEN** the client targets the canonical `character-service/v5` URL off the UI thread with no authentication headers, aborts cleanly on cancel, and ignores any late response

#### Scenario: Opt-in local sign-in keeps credentials isolated to the OS keychain and memory
- **WHEN** a user explicitly initiates D&D Beyond sign-in (or supplies a session cookie via the fallback input) for a local profile
- **THEN** the long-lived session cookie is written exclusively to the OS keychain keyed by profile ID, any short-term bearer token is held only in memory and refreshed before expiry, and no cookie or token appears in profile JSON, vault JSON, campaign SQLite, logs, CLI arguments, stdout, or P2P messages

#### Scenario: Normalizing short ddb.ac and sheet-pdfs character links
- **WHEN** a user submits `https://ddb.ac/characters/12345678` or `https://www.dndbeyond.com/sheet-pdfs/kestrel_12345678.pdf`
- **THEN** the importer normalizes both inputs to character ID `12345678` and its canonical `character-service/v5` URL while continuing to reject untrusted hosts, userinfo, custom ports, and non-numeric IDs

## ADDED Requirements

### Requirement: Merge D&D Beyond character re-imports while preserving local play state
The importer SHALL provide an in-place update merge that refreshes D&D Beyond-sourced stats, classes, max HP, defenses, and DDB-managed entries while preserving clamped local HP, temp HP, death saves, clamped hit dice, currency, custom non-DDB actions and items, local notes, campaign links, and remaining limited-use counts matched by stable DDB IDs (with unambiguous name fallback for legacy imports), returning a diff summary for preview before saving.

#### Scenario: Re-importing a leveled-up character refreshes stats while preserving play state and custom entries
- **WHEN** a user runs an in-place update on a character named `Kestrel` whose incoming D&D Beyond payload increases level and max HP while the local copy has reduced HP, temp HP, death save marks, coins, a custom action `Iron Blade`, and local notes
- **THEN** the merged character updates level, max HP, abilities, and DDB-managed entries, preserves HP clamped to the new max, temp HP, death saves, currency, `Iron Blade`, local notes, and campaign links, and returns a structured diff preview

#### Scenario: Matching limited-use actions across reordered D&D Beyond arrays
- **WHEN** an incoming D&D Beyond payload reorders actions such that a limited-use feature such as `Arcane Surge` shifts array index while retaining its DDB entity ID (or matching unambiguously by category and name for a pre-Phase-1 legacy import)
- **THEN** the merge carries forward the character's local remaining uses clamped to the new maximum and stores the stable DDB-keyed action ID

### Requirement: Download character portraits asynchronously from allowlisted D&D Beyond hosts
The client SHALL extract `decorations.avatarUrl` (falling back to `avatarUrl`), validate HTTPS URLs against allowlisted D&D Beyond and CurseCDN hosts (including up to 2 redirect hops), download bytes off the UI thread with a 5 MiB size limit, 10 s timeout, and cancellation, normalize portraits via `prepare_token_image`, and treat download failures as non-fatal warnings.

#### Scenario: Downloading a valid allowlisted portrait and rejecting untrusted avatar URLs
- **WHEN** an imported character specifies an HTTPS avatar URL on an allowlisted host such as `www.dndbeyond.com`, versus an HTTP URL, an untrusted host, a disallowed redirect, or an oversized image
- **THEN** the valid portrait downloads asynchronously and normalizes to a square BLAKE3-hashed image, while rejected or failing URLs leave the import succeeding with a non-fatal warning
