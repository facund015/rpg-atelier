# user-profiles Specification

## Purpose

Manages local switchable user profiles containing display name, accent color, and a persistent cryptographic peer identity key so players present a consistent identity across hosted lobbies without cloud accounts.

## Requirements

### Requirement: Persist multiple switchable local user profiles
The system SHALL store user profiles locally (without cloud accounts) including a unique profile identifier, non-blank display name, hex accent color, persistent 32-byte peer identity secret key, and creation/update timestamps, plus the active profile identifier.

#### Scenario: Creating and switching between multiple profiles
- **WHEN** a user creates a second profile with display name `"Lyra"` and accent color `"#22c55e"` and selects it as active
- **THEN** both profiles are persisted to the local profiles index, `"Lyra"` becomes the active profile across restarts, and each profile retains its own distinct persistent cryptographic secret key

#### Scenario: Bootstrapping a default profile on first launch
- **WHEN** the application starts with no existing local profiles file
- **THEN** the system provisions a default active profile with a non-blank display name, default accent color, and newly generated persistent secret key

### Requirement: Edit and remove non-active or remaining user profiles safely
The system SHALL allow renaming a profile, changing its accent color, and removing profiles while preventing blank display names and ensuring at least one valid active profile always remains selected.

#### Scenario: Editing and removing profiles cleanly
- **WHEN** the user edits a profile's display name or accent color, or removes an unused profile
- **THEN** valid edits are saved while preserving the profile's existing peer identity key, blank display names are rejected, and deleting the active profile selects a remaining profile (or provisions a fresh default if the last profile was removed)

### Requirement: Scope optional D&D Beyond credentials per local profile without persisting secrets in profile storage
The system SHALL scope optional D&D Beyond OS keychain credentials by local profile ID (plus the reserved `GM_VAULT_PROFILE_ID` for the GM vault), delete associated keychain credentials on sign-out or profile removal, and never persist D&D Beyond cookies or bearer tokens inside `user_profiles.json`.

#### Scenario: Scoping sign-in per profile and removing credentials cleanly
- **WHEN** a user signs into D&D Beyond on one profile, switches to another profile, or removes the signed-in profile
- **THEN** credentials remain isolated to the original profile's keychain entry (not active on the second profile), profile removal clears that profile's keychain entry, and `user_profiles.json` contains no session cookies or bearer tokens
