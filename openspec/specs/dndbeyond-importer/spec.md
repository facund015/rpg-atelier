# dndbeyond-importer Specification

## Purpose

Parses and maps public D&D Beyond `character-service/v5` JSON payloads (from Public URL/ID fetch or local `.json` files) into editable `"dnd5e"` Offline Character Vault records without cookie scraping or bundled third-party rules text.

## Requirements

### Requirement: Parse and map D&D Beyond v5 character JSON payloads into offline vault characters
The system SHALL parse D&D Beyond `character-service/v5` JSON payloads (either loaded from a local `.json` file or fetched from a public character URL/ID), detect whether the payload targets `D&D 5e (2014)` or `D&D 5.5e (2024)`, reduce base stats and core modifiers into a valid `"dnd5e"` Offline Character Vault record, and return structured import warnings for any unmapped or overridden fields.

#### Scenario: Importing a local D&D Beyond v5 JSON file with edition detection and modifier reduction
- **WHEN** a user supplies a valid D&D Beyond v5 JSON file containing character name, classes, base ability scores, modifiers, hit points, and skill/save proficiencies
- **THEN** the importer detects the character's edition (`"2014"` or `"2024"`), produces a populated `"dnd5e"` LocalCharacter draft with computed ability totals, level, HP, AC, and proficiencies, and reports any unsupported modifier types as non-fatal warnings

#### Scenario: Rejecting private, unreachable, or malformed D&D Beyond inputs cleanly
- **WHEN** a user submits a malformed URL/ID, an invalid JSON file, or a private D&D Beyond character URL that returns an authorization error
- **THEN** the importer fails with a clear actionable error (instructing the user to set character privacy to Public or upload a local JSON export) without crashing or creating a partial character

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

### Requirement: Import structured attacks, spells, features, defenses, inventory, and currency from D&D Beyond JSON
The D&D Beyond importer SHALL populate `sheet_inventory`, `currency`, `sheet_attacks`, `sheet_spells`, `sheet_features`, `damage_resistances`, `damage_vulnerabilities`, and `damage_immunities` from `character-service/v5` JSON payloads, strip HTML markup from descriptions, enforce mutually exclusive attack/save resolution on `SheetAction`, and preserve all imported structured fields across `set_imported_character_edition`.

#### Scenario: Importing a synthetic D&D Beyond payload preserves structured combat and inventory entries
- **WHEN** a D&D Beyond JSON payload containing coins, weapons, magic gear with resistance modifiers, spells, features, racial traits, feats, and character defenses is parsed via `parse_dndbeyond_json` and toggled between editions via `set_imported_character_edition`
- **THEN** the resulting character sheet contains the matching `currency`, `sheet_inventory`, `sheet_attacks`, `sheet_spells`, `sheet_features`, and defense arrays, and edition switching retains every structured field

#### Scenario: Classifying active versus passive D&D Beyond features without hiding passive traits
- **WHEN** a D&D Beyond payload includes active actions (active `activationType` or attack/save/damage/healing/uses), actions with missing/null/`No Action` activation and no mechanical fields, `hideInSheet: true` entries on `actions` or `feats`, and passive class features, racial traits, or feats
- **THEN** `hideInSheet: true` entries are skipped, null/missing `activationType` stays empty rather than defaulting to `"Action"`, passive entries remain preserved in `sheet_features` (and enrich matching active actions), and the sheet UI separates passive abilities without a `Use` button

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

### Requirement: Parse D&D Beyond spellcasting slots, extended overrides, stat-backed modifiers, and edition accuracy
The D&D Beyond importer SHALL populate `spellcasting_ability`, spell slots (levels 1–9), Pact Magic slots, spell metadata, per-spell and item `limitedUse` entries, `external_ref`, `resetType` `4` as `"None"`, `statId`-backed modifiers, and extended `characterValues` overrides. Slot extraction SHALL ignore `null` or empty subclass `spellRules`, support 20- and 21-row `levelSpellSlots` tables, ignore zero-valued default `overrideSpellSlots`, and keep 2014 non-legacy classes as `"2014"`.

#### Scenario: Parsing spell slots, pact magic, external references, overrides, and edition accuracy
- **WHEN** a D&D Beyond v5 payload includes a non-legacy 2014 class (`isLegacy: false`, non-2024 `sourceId`), class `spellCastingAbilityId`, spell and pact slots, spell metadata, charged item and spell `limitedUse` counters, `resetType: 4`, a `statId`-backed modifier, and `characterValues` overrides
- **THEN** the importer detects edition `"2014"`, sets `spellcasting_ability`, spell/pact slot max and used values, `external_ref`, spell metadata, `"None"` recharge, and applied overrides/modifiers, and preserves clamped slot usage through `merge_dndbeyond_update` and `set_imported_character_edition`

#### Scenario: Deriving slots when subclass spellRules is null and overrideSpellSlots contains zeroes
- **WHEN** a D&D Beyond v5 payload contains a casting class whose `subclassDefinition.spellRules` is `null` (or lacks `levelSpellSlots`) while `definition.spellRules.levelSpellSlots` has 20 or 21 rows, and `overrideSpellSlots` includes default entries with `available: 0` or `value: 0`
- **THEN** the importer falls back to `definition.spellRules`, derives the expected level 1–9 or Pact Magic slot maximums, ignores the zero-valued `overrideSpellSlots` entries, and carries repaired slot maximums cleanly through `merge_dndbeyond_update` and `apply_ddb_inbound_live_sync`

### Requirement: Optionally enrich imported D&D Beyond sheets from loaded local compendium packs
When local `"dnd5e"` v2 compendium packs matching the imported character's edition are loaded, enrichment SHALL fill missing action fields (`description`, `range`, `activation`, `spell_level`, `upcast_scaling`, `upcast_note`, `save_ability`, `save_half_on_success`, `attack_type`, `damage_parts`, `healing_formula`, `ritual`, `concentration`, `uses_max`, `recharge`) by normalized name without overwriting D&D Beyond IDs, `external_ref`, or computed bonuses.

#### Scenario: Enriching missing descriptions from a matching local compendium pack
- **WHEN** an imported `"dnd5e"` character contains a spell or feature with an empty description and missing v2 fields and a matching entry exists in a loaded local v2 pack for the same edition, versus when no packs are loaded
- **THEN** enrichment fills only the missing fields while preserving D&D Beyond IDs, `external_ref`, and computed bonuses, and leaves the character unchanged when no matching packs are loaded

### Requirement: Sign in locally via on-demand native WebView subprocess or session-cookie fallback
When D&D Beyond auth is enabled, the system SHALL offer opt-in sign-in via a temporary native WebView subprocess plus a hidden cookie-paste fallback. It SHALL store `CobaltSession` only in the OS keychain keyed by account ID (`ddb_<hex>` or existing ID), clear transient data, print only status keywords, and compile out cleanly when disabled.

#### Scenario: Signing in and out with the native WebView subprocess
- **WHEN** a user starts D&D Beyond sign-in for a new or existing saved account and completes authentication (including any OAuth popup flow)
- **THEN** the helper subprocess captures `CobaltSession` for `dndbeyond.com`, saves it directly to the OS keychain keyed by that account ID, closes popups and clears transient browsing data, prints only `ok`, and global sign-out deletes the keychain entry and clears cached tokens

#### Scenario: Using the hidden session-cookie fallback without leaking credentials
- **WHEN** a user expands the hidden cookie-paste fallback, enters a `CobaltSession` value, or views the macOS sign-in dialog
- **THEN** the dialog displays a macOS passkey hint, saves the pasted cookie directly into the OS keychain under the target account ID, never writes cookies or bearer tokens into JSON files, SQLite, logs, CLI arguments, stdout, or P2P frames, and refuses empty inputs cleanly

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

### Requirement: Link a D&D Beyond campaign via active-campaigns picker, character auto-prompt, or URL fallback
The system SHALL normalize positive numeric IDs and trusted HTTPS or schemeless `dndbeyond.com`/`ddb.ac` campaign URLs (`/campaigns/<id>`, `/campaigns/join/<id>`), rejecting zero, non-numeric IDs, userinfo, custom ports, and untrusted hosts. For `"dnd5e"` campaigns, the GM UI SHALL offer an `active-campaigns` picker when signed in, a manual ID/URL fallback, an unlink control, and a dismissible auto-prompt banner when unlinked and a linked character carries a campaign ID.

#### Scenario: Normalizing valid and invalid D&D Beyond campaign links
- **WHEN** a user submits `884201`, `https://www.dndbeyond.com/campaigns/884201`, or `https://ddb.ac/campaigns/join/884201`, versus `0`, `https://example.com/campaigns/884201`, or a URL with userinfo or a custom port
- **THEN** valid inputs normalize to `884201` while invalid or untrusted inputs are rejected with a clear validation error

#### Scenario: Linking via auto-prompt banner or active-campaigns picker
- **WHEN** a GM opens an unlinked `"dnd5e"` campaign containing a character linked to D&D Beyond campaign `884201` (or refreshes active campaigns while signed in) and activates the link action, then later clicks Unlink
- **THEN** the campaign persists `884201`, updates any connected lobby peers, shows the linked status in the Play tab and Account modal, and clears the link cleanly on Unlink

### Requirement: Serialize RPG Atelier dice outcomes into D&D Beyond Game Log RollRequest payloads
The system SHALL serialize RPG Atelier dice outcomes into D&D Beyond `RollRequest` and `GameLogEvent` JSON payloads using `source = "rpg-atelier"` (never `"avrae"`), `eventType = "dice/roll/fulfilled"`, UUIDv4 identifiers, and `d4`–`d100` `SUM`/`MIN`/`MAX` notation. Every emitted die term SHALL satisfy `count == dice.len()`, unsupported or subtracted/multiplicative dice SHALL fold into `constant`, and `result.total` SHALL always equal the RPG Atelier roll total.

#### Scenario: Serializing standard, advantage, disadvantage, and critical rolls
- **WHEN** standard `1d20+5`, advantage `2d20kh1+5`, disadvantage `2d20kl1+3`, or critical damage dice outcomes are serialized
- **THEN** the payload sets `source = "rpg-atelier"`, emits valid `d20` or damage die terms with `operation = 0`, `2`, or `1` and matching `rollKind`, preserves exact die values, and matches `outcome.total`

#### Scenario: Preserving count and total invariants on filtered, rerolled, or non-standard expressions
- **WHEN** expressions such as `4d6kh3`, `4d6dl1`, `2d6ro1`, subtracted dice (`1d20-1d4`), unsupported sizes (`2d3+1`), or multiplicative expressions (`(1d6+2)*2`) are serialized
- **THEN** every emitted term has `count == dice.len()`, non-representable contributions fold into `constant`, and `result.total` equals `outcome.total`

### Requirement: Post outbound dice/roll/fulfilled events to D&D Beyond Game Log from the rolling peer
When `ddb-auth` is enabled, a campaign is linked, and the rolling peer is signed in, the system SHALL asynchronously post `dice/roll/fulfilled` events to `https://game-log-rest-live.dndbeyond.com/v1/postMessage` using that peer's own in-memory bearer token and JWT `nameidentifier` user ID, retrying once on HTTP `401`. It SHALL post general dice, checks (including saves), actions, and single-actor initiative rolls while keeping failures non-fatal and redacting secrets.

#### Scenario: Posting campaign-scoped and hidden-token self-scoped rolls with 401 refresh retry
- **WHEN** a signed-in GM or remote player executes a supported roll in a linked `"dnd5e"` campaign (with the first POST returning `401` before a token refresh succeeds), or the GM rolls for an actor whose active-scene tokens are all hidden from players
- **THEN** the rolling peer posts `dice/roll/fulfilled` with `source = "rpg-atelier"` after refreshing once, uses `messageScope = "userId"` for hidden-token GM rolls and `"gameId"` otherwise, and attaches character entity metadata only for characters owned by and linked to that peer

#### Scenario: Keeping unlinked, signed-out, offline, and no-default-features flows non-fatal
- **WHEN** a roll runs while the campaign is unlinked, the rolling peer is signed out, the Game Log returns `403` or a network error, or the workspace is compiled with `--no-default-features`
- **THEN** the local RPG Atelier roll still completes normally, no credentials appear in errors or logs, and `--no-default-features` builds cleanly without warnings

### Requirement: Parse, filter, format, and deduplicate inbound D&D Beyond Game Log events
The system SHALL parse inbound `dice/roll/fulfilled` and `character-sheet/character-update/fulfilled` JSON envelopes (`data.characterId` with `entityId` fallback) using tolerant `rollType`/`rollKind` deserialization for damage-type labels and `"healing"`. It SHALL ignore `source == "rpg-atelier"` echoes, `dice/roll/pending`, empty roll arrays, and unknown event types, format rolls with `(DDB)` attribution for log display, and deduplicate IDs in a bounded set.

#### Scenario: Parsing inbound rolls and sheet updates while ignoring echoes and pending events
- **WHEN** inbound frames carry a `dice/roll/fulfilled` event from `"web"`, a `character-sheet/character-update/fulfilled` event with `data.characterId` or `entityId`, a self-echo with `source = "rpg-atelier"`, a `dice/roll/pending` event, or an unknown event type
- **THEN** the parser emits typed roll and character-update events for the first two and silently ignores the echo, pending, and unknown frames

#### Scenario: Handling damage-type labels, multi-roll events, and bounded deduplication
- **WHEN** an inbound `dice/roll/fulfilled` event contains non-standard damage-type `rollType` strings (such as `"fire"` or `"healing"`), multiple roll entries, or more than 512 distinct event IDs are processed
- **THEN** the parser maps the entries cleanly without failing, formats a readable `(DDB)` summary, and evicts the oldest event ID once the 512-entry bound is exceeded

### Requirement: Receive live inbound Game Log events via WebSocket with adaptive polling fallback
When signed in with `ddb-auth` enabled and a `"dnd5e"` campaign is linked, the client SHALL connect to `wss://game-log-api-live.dndbeyond.com/v1` with its in-memory bearer token and JWT `userId`, refresh once on `401`, reconnect with backoff, and redact the `stt` query token. When WebSocket is unavailable or unlinked, it SHALL poll owned `sync_inbound` characters every 15–30 s and show `WS live`, `Polling`, `Offline`, or `Re-auth needed`.

#### Scenario: Receiving live WebSocket events with 401 refresh and secret redaction
- **WHEN** the Game Log WebSocket returns `401` before succeeding after a token refresh, delivers live roll and character-update text frames, or encounters a connection error whose message includes the bearer token
- **THEN** the worker refreshes the in-memory JWT once, delivers both events live, reports `WS live`, and replaces any bearer token text with `[REDACTED]` in status and error strings

#### Scenario: Falling back to adaptive v5 polling when WebSocket fails or campaign is unlinked
- **WHEN** the WebSocket repeatedly fails to connect or the user enables `sync_inbound` on an owned character in an unlinked campaign
- **THEN** the worker reports `Polling`, fetches `character-service/v5` every 15–30 seconds for owned `sync_inbound` characters, skips unchanged payloads, and compiles out cleanly under `--no-default-features`

### Requirement: Apply inbound D&D Beyond live sheet updates with echo suppression and local preservation
For linked characters with the opt-in `Sync from D&D Beyond` (`sync_inbound`) toggle enabled, the system SHALL merge live D&D Beyond HP, max HP, temp HP, death saves, spell and pact slots, DDB-matched limited uses, currency, inspiration / heroic inspiration, and exhaustion (`conditions` `id == 4`, `0..=6`) while preserving custom non-DDB actions, custom items, and local notes. It SHALL suppress outbound echo `PUT`s and route remote player updates through GM-validated `UpdateActorSheet`.

#### Scenario: Applying inbound live updates without echo writes or local data loss
- **WHEN** an inbound `character-service/v5` payload updates HP, temp HP, death saves, spell or pact slots, a DDB-matched limited-use counter, currency, inspiration, and exhaustion on a `sync_inbound` character that also has custom action `Iron Blade` and local notes
- **THEN** RPG Atelier updates only the live play-state fields, preserves `Iron Blade` and local notes, records the inbound snapshot before applying local state, and sends zero outbound echo `PUT` requests

#### Scenario: Routing remote player inbound updates through GM authority
- **WHEN** a remote player receives an inbound character update for an actor they strictly own while another peer does not own that actor
- **THEN** only the owning peer fetches and applies the update, submitting it via GM-validated `UpdateActorSheet`, while the non-owning peer performs no fetch and sends no mutation

### Requirement: Browse and import signed-in account characters from D&D Beyond
When signed in with `ddb-auth` enabled, the import modal SHALL auto-load the account's characters once from `GET https://character-service.dndbeyond.com/character/v5/characters/list?userId={userId}` using Bearer auth with pagination and single `401` refresh. It SHALL show a Refresh button, empty state, and one-click Import rows with a collapsed manual URL/ID fallback, while preserving uncollapsed URL/ID input in update mode and zero-auth public or local `.json` import when signed out.

#### Scenario: Auto-loading signed-in characters and importing with one click
- **WHEN** a signed-in user opens `Import from D&D Beyond` and the character-list request returns one or more characters (including paginated results)
- **THEN** the modal displays each character's name, level/class/campaign summary, `In Vault` badge if already imported, a Refresh button, an Import button that fetches the selected character, and a collapsed manual URL/ID fallback

#### Scenario: Preserving zero-auth, update-mode, and error fallback behavior
- **WHEN** the user is signed out, opens `Update from D&D Beyond`, switches profiles, or the character-list request returns empty or fails
- **THEN** signed-out and update modes keep the URL/ID input uncollapsed without auto-loading, switching profiles clears the cached list, and empty or failed loads show a clear message with manual URL/ID and local `.json` import available

### Requirement: Keep D&D Beyond and compendium notes free of redundant feat and equipment dumps
`parse_dndbeyond_json` SHALL NOT dump feats or equipped items into `feats_notes` or `general_feats`, preserving `origin_feat` on `"2024"` sheets and local notes across merges and edition toggles. `apply_entry_to_sheet` SHALL NOT append compendium entries to `feats_notes`, `general_feats`, `spell_notes`, or `inventory_notes`, and D&D Beyond managed-action checks SHALL match `"ddb_"` IDs.

#### Scenario: Importing a D&D Beyond character or applying compendium feats without duplicating notes
- **WHEN** a `"2014"` or `"2024"` D&D Beyond payload with feats and equipped items is imported via `parse_dndbeyond_json`, or a compendium `"feats"`, `"traits"`, `"spells"`, or `"items"` entry is applied via `apply_entry_to_sheet`
- **THEN** `feats_notes`, `general_feats`, `spell_notes`, and `inventory_notes` remain empty, feats and traits appear in `sheet_features`, spells appear in `sheet_spells`, equipped items appear in `sheet_inventory`, and `"2024"` imports still set `origin_feat`

#### Scenario: Preserving manual local notes across re-import merges and edition toggles
- **WHEN** a character with existing manual text in `feats_notes` or `general_feats` undergoes `merge_dndbeyond_update` or `set_imported_character_edition`
- **THEN** the existing manual note text is preserved without overwriting it or injecting feat or item dumps

### Requirement: Import higher-level spell scaling metadata from D&D Beyond JSON
The D&D Beyond importer SHALL parse `atHigherLevels` (`scaleType` `"spellscale"`, `"spelllevel"`, and `"characterlevel"`, `higherLevelDefinitions`, `points`, and descriptive notes) from spell modifiers and definitions into `SheetAction.upcast_scaling` and `upcast_note`. `"characterlevel"` entries on cantrips (`level == 0`) SHALL map to `UpcastMode::CharacterLevel` without enabling slot upcasting, and all rules SHALL survive merges and edition switches.

#### Scenario: Importing spellscale and spelllevel entries while skipping characterlevel cantrips
- **WHEN** a D&D Beyond v5 payload includes a `"spellscale"` spell with modifier/definition dice scaling, a `"spelllevel"` spell with threshold `higherLevelDefinitions` or `points` entries, and a `"characterlevel"` cantrip
- **THEN** the importer populates structured `upcast_scaling` (and `upcast_note` when descriptive text is present) on the leveled spells, leaves `"characterlevel"` cantrip slot scaling empty, and emits no import failure

#### Scenario: Importing characterlevel cantrip scaling metadata
- **WHEN** a D&D Beyond v5 payload includes a `"characterlevel"` cantrip such as `Spark Flick` with `higherLevelDefinitions` or `points` entries
- **THEN** the importer populates `UpcastMode::CharacterLevel` scaling (and any `upcast_note`) on `Spark Flick` while keeping slot upcasting disabled

#### Scenario: Re-importing and switching editions preserves scaling accurately
- **WHEN** a character with both a D&D Beyond-imported spell and a custom spell containing `upcast_scaling` runs `merge_dndbeyond_update` and `set_imported_character_edition`
- **THEN** the D&D Beyond spell refreshes its scaling and `upcast_note` (detecting changes in the diff summary), the custom spell preserves its scaling unchanged, and edition switching retains all scaling fields

### Requirement: Cache D&D Beyond keychain session state in memory to avoid repeated OS prompts
`DdbAuthManager` SHALL cache per-account session presence, secret value, and keychain read errors in memory (serialized across concurrent readers), reading from the OS keychain at most once per credential key per session until `save_session`, `sign_out`, WebView sign-in completion, or explicit retry invalidates it, while never scanning all local profiles eagerly on startup or idle Main Menu frames and never persisting secrets to disk or logs.

#### Scenario: Repeated UI checks, concurrent readers, and JWT refreshes perform one keychain read
- **WHEN** UI frames repeatedly check saved session status, concurrent threads request tokens on cold launch, and short-term bearer JWTs expire and refresh for the same account ID
- **THEN** the OS keychain is queried at most once for that account ID and cached secrets never appear in `Debug` output, logs, or persisted files

#### Scenario: Keychain errors cache without prompt loops and WebView sign-in invalidates the cache
- **WHEN** an OS keychain read returns an error or denial, and later the user clicks `Retry Keychain` or finishes native WebView sign-in for that account ID
- **THEN** subsequent UI frames do not re-query the keychain while the error is cached, `Retry Keychain` displays and clears the cached error to retry, and WebView sign-in invalidates the cache so the newly saved session loads cleanly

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
