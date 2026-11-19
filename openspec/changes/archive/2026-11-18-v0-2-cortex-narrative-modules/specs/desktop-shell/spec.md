## MODIFIED Requirements

### Requirement: Create or open a campaign from the desktop shell
The application SHALL require the Game Master to select a system pack from registered built-in packs and valid module options or one-click setup presets (when the chosen pack declares a `setup` specification) before confirming campaign creation, auto-assigning a local database file path unless a custom path is provided, and SHALL allow opening any existing campaign from its saved card or file path while compiling the active pack from its persisted `system_config` when present.

#### Scenario: Creating a campaign in the UI
- **WHEN** the user enters a campaign name, leaves the system pack unselected initially, then selects `D&D 5e Starter` and confirms creation
- **THEN** `Create Campaign` remains disabled until a system pack is selected, and confirming creates the system-formatted database, records it in the saved campaigns list, and opens the active campaign workspace

#### Scenario: Creating a campaign with a chosen modular system pack in the UI
- **WHEN** the user enters a campaign name, selects `Cortex Prime`, applies a one-click preset or adjusts `System Modules` checkboxes or selectors (keeping setup valid), and confirms creation
- **THEN** `Create Campaign` stays disabled with an inline validation prompt while any module cardinality constraint is violated, and valid confirmation creates the modular SQLite database, records it in the saved campaigns list, and restores its assembled pack schema on create and reopen

### Requirement: Inspect, edit, link, and roll character sheets from the session drawer
Users SHALL browse permitted actors, create/assign/delete actors per role permissions, edit permitted sheets (hiding `gm_only` sections and actions), respond against or push Contests through queued GM opposition, and trigger checks with wrapped manifest roll modes.

#### Scenario: Triggering a scripted D&D check roll from the Characters drawer tab
- **WHEN** a user opens the `Characters` view in a `"dnd5e"` campaign, selects an actor they own (or any actor as GM), selects `Advantage`, and triggers an ability or skill check
- **THEN** the client evaluates the scripted check formula using the actor's live sheet values, appends the evaluated roll outcome to the session log, and syncs it across connected peers

#### Scenario: GM raises queued opposition and targeted player resolves with chosen traits
- **WHEN** the GM configures opposition in the `Play` tab (`Opposition Queue`) and raises one or more challenges targeting `"All Characters"` or a specific character
- **THEN** the host logs and pushes each challenge to the queue, the targeted character's `Characters` drawer displays the queued target without exposing GM opposition controls on player sheets, and rolling against `#1` evaluates chosen traits against the target and dequeues `#1` cleanly

#### Scenario: Player or GM pushes and escalates Contests via the opposition queue
- **WHEN** a player or GM checks `Push roll as Contest` and triggers an eligible actor roll with wrapped roll modes
- **THEN** the host logs the roll, enqueues the Contest target while hiding self-pushed contests on the challenger's sheet, and routes winning replies against queued Contests back to the original challenger
