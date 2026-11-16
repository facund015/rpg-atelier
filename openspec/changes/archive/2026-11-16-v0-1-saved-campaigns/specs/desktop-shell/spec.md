# Spec Delta

## MODIFIED Requirements

### Requirement: Create or open a campaign from the desktop shell
The application SHALL allow the user to create a new local campaign by name (automatically assigning a local database file path unless a custom path is provided) or open an existing campaign from its saved card or file path and display its loaded name and session log.

#### Scenario: Creating a campaign in the UI
- **WHEN** the user enters a campaign name and confirms creation
- **THEN** the application creates the campaign database at an auto-generated or specified path, records it in the saved campaigns list, and displays the active campaign workspace

### Requirement: Present a unified campaign and lobby Launcher view
When no local campaign is open and no remote lobby is connected, the application SHALL render a centered Launcher workspace containing campaign creation/opening controls, a manual lobby join card, the saved campaigns card list, and the saved lobbies bookmark list.

#### Scenario: Returning to Launcher on idle or close
- **WHEN** the application starts with no active campaign or the user clicks `Main Menu`, leaves a lobby, or closes the window while a campaign or remote session is open
- **THEN** the window returns cleanly to the Launcher view without exiting the application or showing an empty grid canvas

## ADDED Requirements

### Requirement: Display saved campaigns as Launcher cards for one-click opening
When not hosting or connected to a campaign, the application SHALL display previously created or opened campaigns as Launcher cards with one-click `Open` and non-destructive `Remove` controls.

#### Scenario: Opening and removing a saved campaign card
- **WHEN** the Game Master clicks `Open` on a saved campaign card
- **THEN** the application opens that campaign's SQLite database directly without requiring manual filename entry, and clicking `Remove` removes the card from the Launcher while preserving the SQLite file on disk
