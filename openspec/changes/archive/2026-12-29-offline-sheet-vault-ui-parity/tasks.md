# Tasks

## 1. Shared Standalone Action Helper & Pack Section Parity

- [x] 1.1 Extract `execute_standalone_sheet_action` from `execute_vault_action` and add `execute_offline_draft_action` in `crates/atelier-app/src/main.rs`; verify existing Character Vault action tests pass with `cargo test -p atelier-app vault_character_view`.
- [x] 1.2 Include `id_scope == "offline"` in `should_skip_pack_section` in `crates/atelier-app/src/main.rs` so D&D 5e offline drafts suppress duplicate raw `identity` and `spellcasting` sections; verify with `cargo check -p atelier-app`.

## 2. Unified Offline Sheet Editor UI

- [x] 2.1 Refactor `render_offline_draft_editor` in `crates/atelier-app/src/main.rs` into the Character Vault two-card layout: top navigation and context card (`Back`, campaign title, `Character` selector, `Unsynced Draft` / `Base rev N`, `Discard Draft`) and bottom sheet card hosting `render_character_header_card` (with optional linked-vault portrait) and `render_character_sheet_body`, plus the pack-compile-error fallback; verify with `cargo check -p atelier-app`.
- [x] 2.2 Wire all `CharSheetDeferredOps` (`pending_trait_remove`, `exec_action`, `uses_reset_op`, `remove_action_op`, `rest_op`, `trigger_check`, and `changed` edits) plus `standalone_sheet_cache` invalidation on every draft mutation and `Discard Draft` in `render_offline_draft_editor`; verify with `cargo check -p atelier-app`.
- [x] 2.3 Add headless UI tests in `crates/atelier-app/src/main.rs` verifying unified Offline Sheet rendering (two-column layout on wide viewports, no duplicate raw identity/spellcasting sections, live passive item bonuses, check rolls, spell slot spending and rest, and `Discard Draft` cache refresh), and confirm `offline_character_drafts_fast_forward_and_gm_conflict_resolution` passes under `cargo test -p atelier-app offline_character`.

## 3. Compendium Browser Offline Draft Target

- [x] 3.1 Add `CompendiumApplyTarget::OfflineActor { lobby_id: String, actor_id: i64 }`, `compendium_browser_target_offline_actor_id: Option<i64>`, `add_compendium_entry_to_offline_actor`, and offline target selection in `render_compendium_browser_modal` when `offline_draft_lobby_id.is_some()` (preserving Vault target behavior outside Offline Sheet), and add a headless test verifying applying a compendium entry to an open Offline Sheet marks it dirty and updates the rendered sheet; verify with `cargo test -p atelier-app offline`.

## 4. Full Verification

- [x] 4.1 Run `RUSTFLAGS="-D warnings" cargo test -p atelier-app` and `RUSTFLAGS="-D warnings" cargo check --workspace --no-default-features`, confirming all tests pass with 0 failures and 0 warnings.
