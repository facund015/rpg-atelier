# Tasks

## 1. Browser Target State & Inline Selector (`atelier-app`)

- [x] 1.1 Add `compendium_browser_target_actor_id: Option<i64>` and `compendium_browser_target_vault_id: Option<String>` to `AtelierApp` in `crates/atelier-app/src/main.rs`, reset both to `None` inside `open_compendium_browser` (and clear `compendium_browser_target_actor_id` when closing/leaving a campaign), and refactor `add_compendium_entry_to_actor` and `add_compendium_entry_to_vault_character` (keeping `add_compendium_entry_to_selected_character` and `add_compendium_entry_to_selected_vault_character` delegating to them); verify `cargo check -p atelier-app`.
- [x] 1.2 Add target-list resolution helpers (editable campaign actors with `(NPC)`/`(Monster)` tags and duplicate-name `#{id}` disambiguation; compatible Character Vault characters filtered by `system_id` outside a campaign) and render the fused `Add to <target>` split button with flush dropdown arrow extension (`icons::CARET_DOWN` + `Popup::menu` with `set_sublayer`) in both `Installed Packs` and `Campaign Snapshots` preview action bars of `render_compendium_browser_modal`; verify `cargo check -p atelier-app`.

## 2. Headless UI Tests & Verification

- [x] 2.1 Add headless UI tests in `crates/atelier-app/src/main.rs` verifying: (a) the fused `Add to <target>` split button and arrow extension switch campaign targets across both `Installed Packs` and `Campaign Snapshots` without changing `selected_actor_id` and persist while browsing; (b) remote player ownership scoping, `(NPC)`/`(Monster)` and duplicate-name `#{id}` labels, stale/deleted target fallback, and hidden controls on non-applicable entries; and (c) Character Vault target switching filtered by system compatibility outside an open campaign. Verify targeted tests pass via `cargo test -p atelier-app compendium_browser`.
- [x] 2.2 Run `cargo test -p atelier-app`, `cargo check --workspace --no-default-features`, and `openspec validate "compendium-browser-target-selector" --strict`, confirming zero failures and zero warnings.

## Workflow follow-up

- Sync the `desktop-shell` delta spec, archive the change with `openspec-archive-change`, and open a PR onto `main`.
