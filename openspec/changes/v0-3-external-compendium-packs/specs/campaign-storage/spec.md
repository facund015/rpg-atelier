## ADDED Requirements

### Requirement: Persist campaign-scoped snapshots of referenced compendium entries
The system SHALL persist self-contained JSON snapshots of compendium entries added to or referenced by a campaign inside the campaign's SQLite database (with clean schema migration from prior versions) so campaigns reopen cleanly and connected players view active entries even when the originating external pack is absent or moved.

#### Scenario: Snapshotting a compendium entry into campaign storage across reopen
- **WHEN** a GM or authorized actor attaches an entry from a mounted local compendium pack to a campaign actor or encounter, unmounts the local pack, and reopens the campaign
- **THEN** the campaign database retains the full entry snapshot (ID, source pack metadata, category, name, and payload JSON) without broken references or data loss
