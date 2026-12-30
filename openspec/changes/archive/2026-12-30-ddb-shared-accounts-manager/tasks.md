# Tasks

## 1. Account Metadata Store

- [x] 1.1 Add `crates/atelier-core/src/ddb_accounts.rs` (`SavedDdbAccount`, `DdbAccountsStore`, `DdbAccountsError`) with `ddb_<32 hex>` ID generation, atomic save, corrupt-JSON recovery, scope bind/unbind, rename, `user_id` merge, and `migrated_scopes` tracking; export it from `crates/atelier-core/src/lib.rs` and verify unit tests pass via `cargo test -p atelier-core ddb_accounts`.

## 2. App Wiring & Legacy Migration

- [x] 2.1 Wire `DdbAccountsStore` into `AtelierApp` (`with_shell_wiring` with per-test `AtomicU64`-isolated temp path under `cfg!(test)`), add lazy legacy migration helpers (`ensure_legacy_ddb_scope_migrated` and `discover_legacy_ddb_accounts`), account bind/unbind/remove helpers, and centralized ephemeral cache + `DdbInboundWorker` reset on account or profile switch; verify with `cargo check -p atelier-app`.

## 3. Credential Routing

- [x] 3.1 Route all D&D Beyond auth, private fetch, character-list (`ddb_characters_account_id`), active-campaigns, outbound sync, Game Log, and inbound WebSocket/poller call sites through the resolved `account_id` while keeping `CharacterVaultStore` ownership strictly keyed by `active_vault_profile_id()`; verify existing D&D Beyond sync/gamelog/inbound tests compile and pass or are updated cleanly.

## 4. Sign-In, Verification & Profile Removal

- [x] 4.1 Update `DdbLoginTask` and `DdbVerifyTask` to carry `{ account_id, bind_scope, rx }`, persist new accounts on WebView login or cookie-fallback completion, merge duplicate accounts on verified JWT `user_id` match (preserving custom label, repointing bindings, deleting superseded keychain entry), and change `remove_profile` to unbind only the removed profile without deleting shared OS keychain entries; verify with `cargo check -p atelier-app`.

## 5. Main Menu Account Manager & Modal Upgrade

- [x] 5.1 Add the feature-gated `D&D Beyond` Account Manager button in the Main Menu Launcher top bar (`launcher_role.is_none()`, keeping `bar_h` unchanged and showing account indicator when `>= 1` saved accounts exist), migrate `render_ddb_account_modal` to a dimmed, vertically scrollable `egui::Modal` (`Order::Foreground` with `egui::Popup::is_any_open` guard), and render it in both the Launcher and active tabletop sessions (`snapshot.is_some()`); verify visually/via UI test layout checks.

## 6. Per-Role / In-Modal Account Switcher

- [x] 6.1 Upgrade `render_ddb_account_card` with a saved-account `ComboBox` switcher (`None (Signed out)` + saved accounts), scope-only `Disconnect`, `+ Add Account`, `Verify`, and `Retry Keychain` (plus collapsed cookie-paste fallback and macOS passkey hint), and update `render_dndbeyond_import_modal` from `Order::Tooltip` to `Order::Foreground` with the popup-open dismissal guard so nested dropdowns render above the modal; verify with `cargo check -p atelier-app`.

## 7. Decision Note & Feature-Gate Check

- [x] 7.1 Add a brief update note in `vault/10-Decisions/DEC-014 Authenticated D&D Beyond Integration and Sign-In WebView.md` recording account-ID keychain keying bound to GM/profiles, and verify `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features` exits cleanly with zero warnings.

## 8. Integration Verification

- [x] 8.1 Add and update `atelier-app` tests covering shared GM and multi-profile accounts, switching accounts with cache/inbound reset, scope-only `Disconnect` vs. global `Sign Out & Remove`, profile removal preserving shared accounts, lazy legacy migration + single-read keychain caching + `Retry Keychain`, duplicate `user_id` merge, Main Menu Account Manager modal + zero-shift top bar, and zero-secret persistence across `user_profiles.json`, `ddb_accounts.json`, and `character_vault.json`; run `RUSTFLAGS="-D warnings" cargo test -p atelier-core -p atelier-app` and `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features` and confirm all pass with zero warnings.
