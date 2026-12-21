## ADDED Requirements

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
