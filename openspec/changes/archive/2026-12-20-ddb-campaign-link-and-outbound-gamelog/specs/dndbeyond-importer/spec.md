## ADDED Requirements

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
