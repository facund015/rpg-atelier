## ADDED Requirements

### Requirement: Manage local compendium packs and browse entries in the desktop shell
The application SHALL provide a native Compendium Manager control to mount, reload, and unmount local JSON compendium folders or `.zip` archives, plus a searchable Compendium Browser filtered to the active campaign or character's `system_id` and `edition` for inspecting entries and copying snapshots into play.

#### Scenario: Mounting a pack and inserting an entry snapshot from the Compendium Browser
- **WHEN** the user mounts a valid local compendium folder in the Compendium Manager, opens the Compendium Browser, filters by category and search text, and clicks `Add to Campaign` or `Add to Character`
- **THEN** the UI lists the mounted pack status and entry count, displays matching entries with structured details, and inserts a self-contained snapshot into the active target without blocking the UI thread
