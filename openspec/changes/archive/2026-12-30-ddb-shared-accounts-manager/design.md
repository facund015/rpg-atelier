# Design

## Context

See `proposal.md` for motivation and scope. Currently `atelier-app` passes `active_vault_profile_id()` (`"gm_vault"` in GM mode or `user_profiles.active().id` in Player mode) directly as the OS keychain key into `DdbAuthManager`, `ddb_sync`, `ddb_gamelog`, `ddb_inbound`, `ddb_campaigns`, `ddb_user_characters`, and `--ddb-login --profile <id>`. `atelier-net::ddb_auth` already treats that key as an opaque `[A-Za-z0-9_-]{1,128}` string, so decoupling credential identity from local profile identity requires no wire or keychain-protocol breakage.

Two existing UI quirks also affect this feature:
1. `render_ddb_account_modal` uses a fixed `290 px` `Order::Tooltip` `egui::Area` and is only called in the Launcher (`snapshot.is_none()`), not in active tabletop sessions (`snapshot.is_some()`).
2. `render_dndbeyond_import_modal` uses `Order::Tooltip`, which would occlude nested `egui::ComboBox` popups rendered inside `render_ddb_account_card`.

## Goals / Non-Goals

**Goals:**
- Persist reusable D&D Beyond account metadata and GM/profile bindings in a non-secret `DATA_DIR/ddb_accounts.json` store in `atelier-core`.
- Keep all OS keychain access strictly behind `DdbAuthManager` with zero cookies or bearer tokens in JSON, SQLite, logs, CLI args, stdout, or P2P frames.
- Migrate existing `<= v0.3.0` per-profile and GM keychain sessions lazily without prompting on startup or forcing users to sign in again.
- Give users one consistent account-management modal from the Main Menu, role headers, and active sessions, plus inline account switching inside the Profile Manager and D&D Beyond Import modals.

**Non-Goals:**
- Changing `CharacterVaultStore` ownership semantics (`local.profile_id` remains scoped to `GM_VAULT_PROFILE_ID` or `UserProfile.id`).
- Changing `--ddb-login --profile <key>` CLI flags or adding cloud sync.
- Eagerly scanning all local profiles' OS keychain entries on app launch or Main Menu idle frames.

## Decisions

### 1. Dedicated `DdbAccountsStore` in `crates/atelier-core/src/ddb_accounts.rs`
- **Alternative considered**: Adding `ddb_account_id` to `UserProfile` in `user_profiles.json`. Rejected because the GM vault (`GM_VAULT_PROFILE_ID`) is not stored in `UserProfilesStore`, and saved accounts exist independently of any single profile.
- **Schema**:
  - `SavedDdbAccount { id: String, label: Option<String>, user_id: Option<String>, username: Option<String>, display_name: Option<String>, created_at: u64, updated_at: u64 }`.
  - `StoredDdbAccounts { accounts: Vec<SavedDdbAccount>, bindings: BTreeMap<String, String>, migrated_scopes: BTreeSet<String> }`.
  - Persisted atomically (write temp file in the same directory, then rename) at `SavedCampaignsStore::default_data_dir().join("ddb_accounts.json")`. Corrupt JSON logs a non-fatal warning and falls back to an empty store.
  - New account IDs use `ddb_<32 lowercase hex chars>` from `OsRng` (36 chars, guaranteed to satisfy `atelier_net::ddb_auth::is_valid_profile_id`).
  - Exported from `crates/atelier-core/src/lib.rs` with zero dependency on `ddb-auth` or keyring crates.
- **Test isolation**: `AtelierApp::with_shell_wiring` allocates a per-test temp `ddb_accounts.json` path using an `AtomicU64` counter under `cfg!(test)` to avoid parallel test collisions.

### 2. Strict Scope ID vs. Credential ID Boundary
- `scope_id = self.active_vault_profile_id()` (`GM_VAULT_PROFILE_ID` or `user_profiles.active().id`) continues to govern `CharacterVaultStore` queries (`list_for_profile`, `find_by_dndbeyond_id`, `local.profile_id == scope_id`).
- `account_id = self.active_ddb_account_id()` resolves `ddb_accounts.binding_for(&scope_id)` (after lazy migration for `scope_id`). All D&D Beyond workers and requests receive `account_id`:
  - `DdbAuthManager` (`has_saved_session`, `save_session`, `sign_out`, `invalidate_cached_session`, `keychain_error`, `verify_and_identity_blocking`)
  - `spawn_authenticated_dndbeyond_fetch`, `spawn_fetch_user_characters`, `spawn_fetch_active_campaigns`
  - `DdbOutboundSyncWorker`, `DdbGameLogDispatcher`, `DdbInboundConfig.profile_id`
  - `render_ddb_sync_bar` and `ddb_characters_account_id` (renamed from `ddb_characters_profile_id`)
- Switching a scope's bound account (or switching the active `UserProfile` to one bound to a different account) clears ephemeral caches (`ddb_active_campaigns`, `ddb_user_characters`, `ddb_campaigns_loaded`, `ddb_campaigns_error`, `ddb_gamelog_status`, `ddb_sync_statuses`), cancels stale fetches, and forces `sync_ddb_inbound_worker_config()`.

### 3. Lazy Legacy Migration (Single-Prompt Safety)
- On startup and idle Main Menu frames, the app never probes the OS keychain for all profiles.
- `ensure_legacy_ddb_scope_migrated(&mut self, scope_id: &str)`:
  - Short-circuits immediately if `binding_for(scope_id).is_some()`, `has_account(scope_id)`, or `is_scope_migrated(scope_id)`.
  - Calls `ddb_auth.has_saved_session(scope_id)` (which caches presence/absence/errors in memory so repeated frames perform at most one keychain read).
  - If `true`, creates `SavedDdbAccount { id: scope_id, label: None, .. }`, binds `scope_id -> scope_id`, marks `scope_id` migrated, and saves. No keychain copy or re-login occurs.
  - If `false` (absent or keychain error), does NOT write `ddb_accounts.json` and does NOT mark migrated, preserving `Retry Keychain` recovery.
- Opening the Main Menu Account Manager calls `discover_legacy_ddb_accounts()` once across `GM_VAULT_PROFILE_ID` and `user_profiles.list()` (skipping already-bound, already-registered, or already-migrated scopes) so users upgrading from `v0.3.0` immediately see all previously signed-in accounts.

### 4. Account Lifecycle, Scope Unbind vs. Global Removal, and Duplicate `user_id` Merge
- `DdbLoginTask` and `DdbVerifyTask` carry `{ account_id: String, bind_scope: Option<String>, rx }`.
- Adding an account from a role/profile creates a fresh `ddb_<hex>` ID and sets `bind_scope = Some(scope_id)`; adding from the Main Menu leaves `bind_scope = None`. Re-authenticating an existing account passes its existing `account_id`.
- On WebView login completion or cookie save for a new `account_id`, persist the `SavedDdbAccount` record (and bind `bind_scope` if set), then start verification.
- On verification success:
  - Record `user_id`, `username`, and `display_name` on `account_id`.
  - If `identity.user_id == Some(uid)` matches another existing saved account `old_id != account_id`, preserve `old_id`'s custom `label` if `account_id` has none, repoint every binding from `old_id` to `account_id`, remove `old_id` from `DdbAccountsStore`, and call `ddb_auth.sign_out(&old_id)` to remove the superseded keychain entry.
- `remove_profile(id)` calls `ddb_accounts.unbind_scope(id)` only; it never calls `ddb_auth.sign_out`.
- Scope `Disconnect` calls `unbind_scope(scope_id)` and resets ephemeral caches/inbound worker; global `Sign Out & Remove` deletes the OS keychain entry via `ddb_auth.sign_out(account_id)`, clears `ddb_account_states.remove(account_id)`, removes the account and all bindings pointing to it, and resets ephemeral caches/inbound worker if the active scope was affected.

### 5. UI Layout, Modal Ordering, and Feature Gating
- **Main Menu Top Bar (`launcher_role.is_none()`)**: Add a `D&D Beyond` button beside Settings gear (gated by `#[cfg(feature = "ddb-auth")]`). When `saved_accounts.len() >= 1`, show `● D&D Beyond` (or `● D&D Beyond (N)` when multiple exist) in `theme::status_ok()`. Keep `bar_h = ui.spacing().interact_size.y.max(30.0)` unchanged so entering GM or Player role causes zero vertical shift.
- **Role Header Button (`launcher_role.is_some()`)**: Preserve `"● D&D Beyond"` when the active scope is bound and signed in (keeps existing layout/header tests passing).
- **`render_ddb_account_modal`**: Replace fixed `290 px` `Order::Tooltip` `Area` with `egui::Modal::default_area(...)` at `Order::Foreground`, dimmed backdrop matching `render_settings_modal`, vertical `ScrollArea`, and `egui::Popup::is_any_open(ctx)` guard so nested `ComboBox` menus render above the modal and clicking options never dismisses it. Render it in BOTH Launcher (`snapshot.is_none()`) and active tabletop sessions (`snapshot.is_some()`).
  - From Main Menu: show full Saved Accounts list (`Used by: GM, Aria`, status, `Verify`, `Rename`, `Sign Out & Remove`, `Re-sign in` / `Retry Keychain`) + `+ Add Account` (WebView sign-in, macOS passkey hint, collapsed cookie paste).
  - From a Role/Profile or active session: show active-scope account card (switcher dropdown, `Disconnect`, `+ Add Account`, `Verify`), optional campaign Game Log status when in a `"dnd5e"` campaign, and a `"Manage Saved Accounts"` section below.
- **`render_dndbeyond_import_modal`**: Change overlay order from `Order::Tooltip` to `Order::Foreground` with the same `popup_open` guard so the `ComboBox` inside `render_ddb_account_card` renders interactively above the modal.
- **`--no-default-features`**: Keep all auth/UI wiring strictly under `#[cfg(feature = "ddb-auth")]` so default-disabled builds compile with zero warnings.

## Risks / Trade-offs

- **Risk: Keychain prompt on Main Menu Account Manager open for users with many profiles** → Mitigation: Only check profiles not already bound/migrated, and never probe on startup or idle frames. Cached results ensure each scope is queried at most once per session.
- **Risk: Duplicate account created briefly before verification resolves** → Mitigation: `user_id` merge runs immediately on verify completion, transferring custom labels and bindings and deleting the superseded keychain entry automatically.
- **Risk: Stale `DdbInboundWorker` or cached campaign list after switching accounts** → Mitigation: Centralize scope-account switches in one helper that clears all ephemeral caches, resets fetch handles, and reconfigures `DdbInboundWorker`.
- **Risk: `Order::Foreground` modal or `ComboBox` dismissal regression** → Mitigation: Gate `Escape` and `should_close()` with `!egui::Popup::is_any_open(ctx)` following the existing `render_launcher_campaign_modal` pattern, and cover clicking inside/outside with UI tests.
