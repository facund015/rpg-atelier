# Proposal

## Why

Many D&D players already maintain characters on D&D Beyond and want to bring them into RPG Atelier without manually re-typing stats, skills, saves, proficiencies, equipment, and features. Providing a native importer that accepts either a Public D&D Beyond character URL or a locally saved character JSON file lets players port characters into their Offline Character Vault cleanly without cookie scraping, browser extensions, or cloud relays.

## What Changes

- Add a D&D Beyond v5 character JSON parser and mapper in `atelier-core` (plus a thin async HTTP fetch helper in `atelier-app` or `atelier-net` for Public URLs) targeting `https://character-service.dndbeyond.com/character/v5/character/{id}?includeCustomItems=true` as well as dropped/selected local `.json` files.
- Detect `2014` (`5e`) vs. `2024` (`5.5e`) edition metadata from the payload, reduce base ability scores and core additive/override modifiers into `"dnd5e"` pack sheet fields (level, abilities, HP, AC, saves, skill proficiencies, core traits/notes), and record unmapped or overridden fields as import warnings.
- Land imported characters directly into the profile's **Offline Character Vault** (`v0-3-offline-character-vault`) and open a post-import review panel so players can verify and tweak values before saving or syncing to a campaign.
- Explicitly exclude private-sheet cookie extraction, browser extension proxies, and bundling third-party rules text; all unit tests use small synthetic JSON fixtures matching the structural payload shape.

## Capabilities

### New Capabilities
- `dndbeyond-importer`: Parse and map D&D Beyond `character-service/v5` character payloads (from Public URL fetch or local JSON file) into editable `"dnd5e"` Offline Character Vault records with edition detection and structured import diagnostics.

### Modified Capabilities
- `desktop-shell`: Add an `Import from D&D Beyond` modal inside the `Local Characters` workspace supporting Public URL/ID input, local `.json` file selection, non-blocking fetch with Cancel, and post-import review before saving.

## Impact

- New module `crates/atelier-core/src/importers/dndbeyond.rs` (pure JSON parsing, edition detection, modifier reduction, and mapping into `LocalCharacter`)
- Async HTTP client dependency (e.g., `reqwest` with rustls or existing minimal HTTP client) for fetching public URLs off the UI thread with timeout and cancellation
- `crates/atelier-app/src/main.rs` (Import modal, background fetch task, warning summary, and handoff into the Offline Character Vault editor)
