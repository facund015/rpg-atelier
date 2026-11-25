## ADDED Requirements

### Requirement: Build and manage standalone local characters from the Player Launcher
The application SHALL provide a `Local Characters` workspace inside the `Player / Co-GM` Launcher allowing players to create, edit, duplicate, and delete standalone offline characters using the system pack sheet renderer and mounted local compendium browser (with manual freeform fallback when no compendium is mounted).

#### Scenario: Creating an offline character in the Player Launcher with compendium lookup
- **WHEN** a user opens `Player / Co-GM`, switches to `Local Characters`, clicks `New Character`, selects `D&D 5e` with the `D&D 5e (2014)` preset, edits sheet fields or picks entries from a mounted compendium, and saves
- **THEN** the new character appears in the profile's Local Characters list with live derived stat previews and persists across restarts

### Requirement: Link, push, and pull vault characters inside live campaign sessions
When connected to a hosted lobby (or in a GM's open local campaign), the application SHALL support creating or linking a compatible vault character to an owned actor, syncing linked updates automatically on open/connect and live broadcasts, showing sync status (`Synced`, `Local Ahead`, `Campaign Ahead`, `Diverged`, `Syncing...`), and offering explicit `Push to Campaign` and `Pull to Vault` controls.

#### Scenario: Linking a vault character and syncing updates with a campaign actor
- **WHEN** a connected player creates or links an offline vault character in a campaign, edits it offline between sessions, and reconnects (or triggers `Push to Campaign` / `Pull to Vault`)
- **THEN** the UI displays the accurate sync status, automatically submits offline changes (or pulls non-conflicting GM updates) through GM authority, and updates `last_synced_rev` and the local vault copy once accepted or pulled
