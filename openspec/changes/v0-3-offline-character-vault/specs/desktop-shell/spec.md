## ADDED Requirements

### Requirement: Build and manage standalone local characters from the Player Launcher
The application SHALL provide a `Local Characters` workspace inside the `Player / Co-GM` Launcher allowing players to create, edit, duplicate, and delete standalone offline characters using the system pack sheet renderer and mounted local compendium browser (with manual freeform fallback when no compendium is mounted).

#### Scenario: Creating an offline character in the Player Launcher with compendium lookup
- **WHEN** a user opens `Player / Co-GM`, switches to `Local Characters`, clicks `New Character`, selects `D&D 5e` with the `D&D 5e (2014)` preset, edits sheet fields or picks entries from a mounted compendium, and saves
- **THEN** the new character appears in the profile's Local Characters list with live derived stat previews and persists across restarts

### Requirement: Link, push, and pull vault characters inside live campaign sessions
When connected to a hosted lobby (or in a GM's open local campaign), the application SHALL allow linking a compatible local vault character to an owned actor slot (or requesting a new linked actor), showing sync status (`Synced`, `Local Ahead`, `Campaign Ahead`, `Diverged`), and offering explicit `Push to Campaign` and `Pull to Vault` actions.

#### Scenario: Linking a vault character and syncing updates with a campaign actor
- **WHEN** a connected player links an offline vault character to their assigned campaign actor, edits it offline between sessions, reconnects, and triggers `Push to Campaign` (or `Pull to Vault` after GM edits)
- **THEN** the UI displays the accurate sync status, routes pushed changes through GM authority, and updates both `last_synced_rev` and the local vault copy once accepted or pulled
