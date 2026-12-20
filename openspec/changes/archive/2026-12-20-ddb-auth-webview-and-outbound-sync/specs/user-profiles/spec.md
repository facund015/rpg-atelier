## ADDED Requirements

### Requirement: Scope optional D&D Beyond credentials per local profile without persisting secrets in profile storage
The system SHALL scope optional D&D Beyond OS keychain credentials by local profile ID (plus the reserved `GM_VAULT_PROFILE_ID` for the GM vault), delete associated keychain credentials on sign-out or profile removal, and never persist D&D Beyond cookies or bearer tokens inside `user_profiles.json`.

#### Scenario: Scoping sign-in per profile and removing credentials cleanly
- **WHEN** a user signs into D&D Beyond on one profile, switches to another profile, or removes the signed-in profile
- **THEN** credentials remain isolated to the original profile's keychain entry (not active on the second profile), profile removal clears that profile's keychain entry, and `user_profiles.json` contains no session cookies or bearer tokens
