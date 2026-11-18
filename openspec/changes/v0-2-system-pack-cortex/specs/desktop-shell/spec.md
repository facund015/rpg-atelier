## MODIFIED Requirements

### Requirement: Create or open a campaign from the desktop shell
The application SHALL require the Game Master to select a system pack from registered built-in packs before confirming campaign creation (auto-assigning a local database file path unless a custom path is provided), and SHALL allow opening any existing campaign from its saved card or file path to display its loaded name, active system pack schema, and session log.

#### Scenario: Creating a campaign in the UI
- **WHEN** the user enters a campaign name, leaves the system pack unselected initially, then selects `D&D 5e Starter` and confirms creation
- **THEN** `Create Campaign` remains disabled until a system pack is selected, and confirming creates the system-formatted database, records it in the saved campaigns list, and opens the active campaign workspace

#### Scenario: Creating a campaign with a chosen system pack in the UI
- **WHEN** the user enters a campaign name, selects `Cortex Prime` as the system pack, and confirms creation
- **THEN** the application creates the campaign database formatted for `"cortex"`, records it in the saved campaigns list, and loads the `"cortex"` sheet schema in the active campaign workspace

### Requirement: Inspect, edit, link, and roll character sheets from the session drawer
When a campaign is open or a remote lobby is connected, users SHALL browse permitted characters (GM sees all; players see only their own plus `"Everyone"`), create new characters (self-assigned for players; GM-assigned for GM), delete/assign/link actors (GM), edit permitted sheets including die steps and inline pool toggles, and trigger checks using the active pack's manifest-declared roll modes.

#### Scenario: Triggering a scripted D&D check roll from the Characters drawer tab
- **WHEN** a user opens the `Characters` view in a `"dnd5e"` campaign, selects an actor they own (or any actor as GM), selects `Advantage`, and triggers an ability or skill check
- **THEN** the client evaluates the scripted check formula using the actor's live sheet values, appends the evaluated roll outcome to the session log, and syncs it across connected peers

#### Scenario: Assembling and rolling a Cortex pool from the Characters drawer tab
- **WHEN** a user opens the `Characters` view in a `"cortex"` campaign, sets trait die steps, toggles traits into the active pool, picks a manifest roll mode, and triggers `Roll Selected Pool`
- **THEN** the client evaluates the scripted pool expression, appends the kept total, unkept die size, and excluded roll count to the session log, and syncs the entry across connected peers
