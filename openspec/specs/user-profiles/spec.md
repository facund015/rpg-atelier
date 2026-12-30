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
The system SHALL bind each local profile (plus `GM_VAULT_PROFILE_ID`) optionally to a reusable D&D Beyond account in `DATA_DIR/ddb_accounts.json` (metadata and bindings only), keying OS keychain entries by account ID. Neither `user_profiles.json` nor `ddb_accounts.json` SHALL store cookies or bearer tokens.

#### Scenario: Scoping sign-in per profile and removing credentials cleanly
- **WHEN** a user signs into D&D Beyond on one profile, switches to another profile, or removes a signed-in profile
- **THEN** credentials remain isolated to the original profile's bound account (not active on the second profile), profile removal unbinds that profile without deleting shared keychain entries, global account removal deletes the keychain entry and clears all bindings, and neither `user_profiles.json` nor `ddb_accounts.json` contains session cookies or bearer tokens

#### Scenario: Sharing one D&D Beyond account across profiles and removing a profile safely
- **WHEN** a user binds a signed-in D&D Beyond account to both the GM vault and a local profile `"Aria"`, and later removes `"Aria"`
- **THEN** `"Aria"`'s binding is removed while the shared D&D Beyond account and its OS keychain credential remain active and usable by the GM vault, and neither `user_profiles.json` nor `ddb_accounts.json` contains session cookies or bearer tokens

#### Scenario: Removing a D&D Beyond account globally clears its keychain entry and all bindings
- **WHEN** a user globally signs out and removes a saved D&D Beyond account referenced by the GM vault and two local profiles
- **THEN** the account's OS keychain entry is deleted, all bindings pointing to that account are cleared across GM and player profiles, and neither `user_profiles.json` nor `ddb_accounts.json` retains any cookie or bearer token
