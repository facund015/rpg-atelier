# Proposal

## Why

Users frequently share a single D&D Beyond account across GM mode and multiple local player profiles, or switch between two D&D Beyond accounts across roles and profiles. Today, OS keychain credentials are keyed directly by local profile ID (`"gm_vault"` or `UserProfile.id`), forcing repeated sign-ins for every profile and role and leaving no central Main Menu place to view, rename, verify, or remove saved D&D Beyond accounts.

## What Changes

- Introduce a non-secret `DdbAccountsStore` (`DATA_DIR/ddb_accounts.json`) storing saved D&D Beyond account metadata (`id`, optional custom `label`, `user_id`, `username`, `display_name`, timestamps), scope-to-account bindings (`GM_VAULT_PROFILE_ID` or `UserProfile.id` -> `account_id`), and migrated-scope tracking. No session cookies or bearer tokens are ever stored in this file or any other JSON/SQLite store.
- Key OS keychain entries (`DDB_KEYRING_SERVICE = "rpg-atelier-dndbeyond"`) by saved D&D Beyond account ID (`ddb_<hex>` for new accounts, or legacy `scope_id` for migrated entries) instead of raw local profile ID, with seamless lazy migration of pre-existing `v0.3.0` keychain entries without requiring re-login or triggering startup prompt storms.
- Add a `D&D Beyond` Account Manager button in the Main Menu Launcher top bar (beside the Settings gear, feature-gated behind `ddb-auth`, keeping top-bar height unchanged so entering a role never shifts the layout). The button opens a dimmed, scrollable `egui::Modal` (`Order::Foreground` with popup-safe dismissal) listing all saved accounts, which roles/profiles use each account, verification/keychain status, and actions to add, verify/refresh, rename, re-sign in, or globally sign out and remove accounts.
- Upgrade `render_ddb_account_card` and `render_ddb_account_modal` (and render the modal during active tabletop sessions as well as on the Launcher) so GM mode, Player/Co-GM profiles, the Profile Manager modal, the D&D Beyond Import modal, and in-session modals let users pick any already signed-in account, switch between accounts, disconnect only the current role/profile without signing out other scopes, or add a new account auto-bound to the active scope.
- Change `remove_profile` to remove only the deleted profile's account binding so removing a local profile never deletes a shared D&D Beyond account's OS keychain entry.
- Deduplicate accounts when identity verification reveals a JWT `user_id` matching an existing saved account, preserving custom labels, repointing all bindings to the newly verified entry, and deleting the superseded keychain entry.

### Out of Scope

- Cloud account syncing across machines.
- Changing `CharacterVaultStore` per-profile character ownership boundaries.
- Adding new D&D Beyond write endpoints.
- Changing the `--ddb-login --profile <id>` subprocess CLI protocol (it already accepts any `[A-Za-z0-9_-]{1,128}` credential key).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `user-profiles`: Update D&D Beyond credential scoping so local profiles and `GM_VAULT_PROFILE_ID` bind optionally to reusable saved D&D Beyond accounts keyed by account ID, and removing a profile unbinds only its reference without deleting shared keychain credentials.
- `dndbeyond-importer`: Add shared multi-profile account storage, switching, cache/worker reset, scope-only disconnect vs. global removal, lazy legacy keychain migration, and verified `user_id` deduplication; update sign-in and keychain-cache requirements to operate on account IDs without scanning all profiles on startup.
- `desktop-shell`: Add a Main Menu top-bar `D&D Beyond` Account Manager button and scrollable dimmed modal (keeping top-bar height invariant), in-role/in-profile account selection and switching, and in-session rendering of the D&D Beyond Account modal.

## Impact

- `crates/atelier-core`: New `ddb_accounts` module (`SavedDdbAccount`, `DdbAccountsStore`, `DdbAccountsError`) exported from `lib.rs`, with atomic persistence, corrupt-JSON recovery, and unit tests.
- `crates/atelier-app`: Wire `DdbAccountsStore` into `AtelierApp` (feature-gated behind `ddb-auth` for auth/UI flows, per-test isolated temp path under `cfg!(test)`), route D&D Beyond auth/fetch/sync/Game Log/inbound workers through resolved `account_id` while keeping `CharacterVaultStore` keyed by `active_vault_profile_id()`, upgrade `render_ddb_account_modal`, `render_ddb_account_card`, and `render_dndbeyond_import_modal` to `Order::Foreground` with popup-safe dismissal, and add the Main Menu top-bar button.
- `crates/atelier-net`: No API breaking change; `DdbAuthManager`, `KeyringCredentialStore`, `ddb_sync`, `ddb_gamelog`, and `ddb_inbound` already accept any valid `[A-Za-z0-9_-]` key string.
- `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md`: Minor follow-up note during implementation reflecting account-ID keying bound to GM/profiles.
- Zero new crate dependencies; `--no-default-features` continues to compile with zero warnings.
