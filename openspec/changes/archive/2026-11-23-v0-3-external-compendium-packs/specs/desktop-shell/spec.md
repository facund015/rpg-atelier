## ADDED Requirements

### Requirement: Manage local compendium packs and browse entries in the desktop shell
The application SHALL provide a top-layer `Compendium Manager` modal overlay to browse and multi-select local JSON compendium folders or `.zip` archives (or drag-and-drop them) so they copy into the OS-standard compendiums directory, inspect/open that folder, reload, and remove imported packs, plus a top-layer searchable `Compendium Browser` modal overlay filtered to the active campaign or character's `system_id` and `edition` for inspecting entries and copying snapshots into play.

#### Scenario: Importing packs via the file explorer and inserting an entry snapshot from the Compendium Browser
- **WHEN** the user selects one or more valid compendium folders or `.zip` archives in the `Compendium Manager` modal overlay, opens the `Compendium Browser` modal overlay, filters by category and search text, and clicks `Add to Campaign` or `Add to Character`
- **THEN** the manager copies the selected packs into the default OS compendiums directory and displays their entry counts, and the browser shows matching entries above a dimmed full-screen backdrop that blocks underlying input and inserts a self-contained snapshot into the active target without blocking the UI thread
