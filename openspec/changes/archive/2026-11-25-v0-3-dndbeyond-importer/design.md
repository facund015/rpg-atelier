# Design: D&D Beyond Character Importer (Public URL + Local JSON)

## Context

Players frequently build D&D `5e (2014)` and `5.5e (2024)` characters on D&D Beyond. D&D Beyond exposes an internal JSON endpoint (`https://character-service.dndbeyond.com/character/v5/character/{CHARACTER_ID}?includeCustomItems=true`) for public characters, and users can also save that JSON locally from their browser. Landing imports into the **Offline Character Vault** (`v0-3-offline-character-vault`) decouples import from live campaigns and lets players verify every field before pushing to a GM-hosted session.

## Goals / Non-Goals

**Goals:**
- Provide a pure, offline-testable parser/mapper in `crates/atelier-core/src/importers/dndbeyond.rs` taking raw JSON bytes (`&[u8]`) and producing `ImportResult { character: LocalCharacter, detected_edition: String, warnings: Vec<String> }`.
- Support both:
  1. **Local `.json` file upload** (zero network dependency, works completely offline).
  2. **Public URL / numeric Character ID fetch** off the UI thread with timeout (e.g., 15s), custom User-Agent, and `Cancel` support.
- Detect `2014` vs. `2024` edition heuristically from v5 payload indicators (e.g., source/definition flags, species/origin fields, mastery/heroic inspiration flags) while allowing the user to override edition in the review modal before saving.
- Reduce core D&D Beyond modifier buckets (`race`, `class`, `background`, `item`, `feat`, `condition`) for ability scores (base + bonus + set/override), max HP (base + CON mod * level + bonuses + override), proficiency flags (saves and skills), armor class estimation, speed, and summary traits/equipment notes.
- Surface every unmapped/ambiguous modifier or complex formula as a visible import warning.

**Non-Goals:**
- Cobalt session cookie extraction, browser extension bridges, or automated login flows.
- Shipping D&D Beyond / WotC rules definitions or spell text inside `rpg-atelier`.
- Exporting or syncing changes back to D&D Beyond.
- AcroForm PDF parsing (explicitly deferred out of v0.3).

## Decisions

1. **URL / ID Normalization**:
   - Accept raw numeric ID (`"12345678"`), standard sheet URLs (`https://www.dndbeyond.com/characters/12345678`, `https://www.dndbeyond.com/profile/<user>/characters/12345678`), or direct `character-service` URLs.
   - Validate the extracted numeric character ID strictly (`u64`) before building the fixed HTTPS URL `https://character-service.dndbeyond.com/character/v5/character/{id}?includeCustomItems=true` to prevent SSRF or arbitrary host fetches.
2. **Envelope Unwrapping**:
   - Support both wrapped `{ "success": true, "data": { ... } }` responses (standard API shape) and direct unwrapped character objects if a user saved the inner `data` object.
3. **Lightweight Modifier Reducer**:
   - Compute total level by summing `classes[].level` (clamped `1..=20`).
   - For each ability (`str..cha`, IDs `1..=6`), combine `stats`, `bonusStats`, `overrideStats`, and active `modifiers` (`type == "bonus"` / `"set"` targeting ability scores).
   - Map `proficiency` modifiers for the 6 saving throws and 18 skills onto `"dnd5e"` boolean sheet fields (`prof_save_*`, `prof_*`), logging expertise/half-proficiency as warnings until richer proficiency tiers are added if needed.
   - Estimate AC from equipped armor/shield + DEX modifier (or override) and log an informational warning reminding the player to verify AC if custom bonuses apply.
4. **Background Fetch & Review UI**:
   - Run HTTP GET on a background thread/Tokio task (mirroring async campaign/map loading in `v0-2-async-campaign-map-loading`) with a monotonic generation counter so cancelled or stale fetches are dropped cleanly.
   - Present the `ImportReviewState` modal showing character name, editable `2014`/`2024` edition selector, key stats preview, and collapsible warnings list, with `Save to Vault` and `Cancel`.

## Risks / Trade-offs

- **Risk**: `character-service/v5` is an unofficial endpoint; D&D Beyond can change JSON field names or block non-browser requests without notice.
  - **Mitigation**: Always support local `.json` file import as a first-class fallback, parse optional fields defensively with `serde_json::Value`, and never fail the entire import for an optional unrecognized field (emit a warning instead).
- **Risk**: Complex homebrew/class-specific AC or HP modifiers may not match D&D Beyond's client-side calculation 100%.
  - **Mitigation**: Land every import in an editable post-import review screen and into the Offline Character Vault before it ever touches a live campaign.
