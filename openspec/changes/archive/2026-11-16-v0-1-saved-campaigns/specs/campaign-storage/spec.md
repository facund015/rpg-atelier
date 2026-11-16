# Spec Delta

## ADDED Requirements

### Requirement: Persist local saved campaign index and auto-generate campaign paths
The system SHALL generate a unique local SQLite campaign file path from a campaign name inside a managed user campaigns directory and maintain a local saved-campaigns index (name, file path, and last opened timestamp) deduplicated by file path and ordered newest-first.

#### Scenario: Generating unique local paths and indexing created campaigns
- **WHEN** the system derives a managed file path for a campaign name or saves a campaign entry
- **THEN** it produces a valid `.sqlite` path inside the managed campaigns folder without overwriting an existing file and persists the campaign entry newest-first without duplicates

#### Scenario: Updating and removing saved campaign bookmarks
- **WHEN** an existing campaign is reopened or removed from the saved campaigns list
- **THEN** reopening updates its name and timestamp in place while removing deletes only the bookmark entry and leaves the underlying campaign database file intact on disk
