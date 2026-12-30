# Spec Delta

## MODIFIED Requirements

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
