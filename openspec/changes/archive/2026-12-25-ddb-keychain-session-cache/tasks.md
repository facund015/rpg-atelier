# Tasks

## 1. In-Memory Session Cache (`atelier-net`)

- [x] 1.1 Add `CachedCobaltSession` (`Present`, `Absent`, `Error`), `session_cache`, `store_io_lock`, `load_session_cached`, `invalidate_cached_session`, and `keychain_error` to `DdbAuthManager` in `crates/atelier-net/src/ddb_auth.rs`; update `has_saved_session`, `save_session`, `sign_out`, and `exchange_and_cache` to use the cache without leaking secrets in `Debug` output.
- [x] 1.2 Add unit tests in `crates/atelier-net/src/ddb_auth.rs` using a counting/injectable mock `CredentialStore` proving repeated `has_saved_session` checks and multiple JWT refreshes read the store at most once, `save_session` writes through without a read, errors cache until `invalidate_cached_session`, concurrent readers serialize to one store read, and `Debug` output never leaks cached secrets; verify with `cargo test -p atelier-net -- --test-threads=1`.

## 2. Subprocess Invalidation, Retry UI, and macOS Signing Docs

- [x] 2.1 In `crates/atelier-app/src/main.rs`, call `self.ddb_auth.invalidate_cached_session(&profile_id)` on `DdbLoginOutcome::SignedIn` inside `poll_ddb_auth_and_sync`, and render cached `keychain_error` with a `"Retry Keychain"` button inside `render_ddb_account_card`.
- [x] 2.2 Add a headless UI test in `crates/atelier-app/src/main.rs` verifying repeated frames hitting `render_role_header` / `render_ddb_account_card` / `render_ddb_sync_bar` perform at most one credential-store read, cache errors without re-querying, and recover when `"Retry Keychain"` is clicked; verify with `cargo test -p atelier-app`.
- [x] 2.3 Add concise macOS local dev code-signing guidance to `README.md` explaining Login Keychain ACL resets on ad-hoc rebuilds and showing the local `codesign` command; verify the Markdown renders cleanly.

## 3. Integration Verification

- [x] 3.1 Run `cargo test -p atelier-core`, `cargo test -p atelier-net -- --test-threads=1`, `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, `cargo build --workspace`, and `openspec validate --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Archive the change with `openspec-archive-change` and sync main specs after implementation passes.
- Commit, push, and open a PR onto `main` closing GitHub issue #93.
