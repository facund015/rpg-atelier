## MODIFIED Requirements

### Requirement: Create or open a campaign from the desktop shell
The application SHALL require selecting a valid system pack and module options or preset before creating a campaign (auto-assigning a local database path unless specified), and SHALL open campaigns and decode battlemap images asynchronously off the UI thread with progress, Cancel controls, and stale-generation guards while restoring persisted system configuration.

#### Scenario: Creating a campaign in the UI
- **WHEN** the user enters a campaign name, leaves the system pack unselected initially, then selects `D&D 5e` and confirms creation with its default edition preset
- **THEN** `Create Campaign` remains disabled until a system pack is selected, and confirming creates the system-formatted database, records it in the saved campaigns list, and opens the active campaign workspace

#### Scenario: Creating a campaign with a chosen D&D edition preset in the UI
- **WHEN** the user enters a campaign name, selects `D&D 5e`, chooses either the `D&D 5e (2014)` or `D&D 5.5e (2024)` setup preset in `System Modules`, and confirms creation
- **THEN** `Create Campaign` stays disabled until a system pack and valid setup selection exist, and confirming creates the campaign database storing the selected `edition` in `system_config` and opens the active campaign workspace

#### Scenario: Creating a campaign with a chosen modular system pack in the UI
- **WHEN** the user enters a campaign name, selects `Cortex Prime`, applies a one-click preset or adjusts `System Modules` checkboxes or selectors (keeping setup valid), and confirms creation
- **THEN** `Create Campaign` stays disabled with an inline validation prompt while any module cardinality constraint is violated, and valid confirmation creates the modular SQLite database, records it in the saved campaigns list, and restores its assembled pack schema on create and reopen

#### Scenario: Opening a campaign and decoding a battlemap asynchronously without freezing the UI
- **WHEN** the Game Master opens an existing campaign (or drops/switches a scene battlemap) containing image bytes to decode
- **THEN** the UI thread remains responsive and displays a loading indicator with a `Cancel` action while SQLite opening, asset reading, and RGBA decoding run on a background worker thread, stale completions after cancellation or opening another campaign are ignored, and valid decoded `ColorImage` data uploads cleanly to GPU texture on the UI thread
